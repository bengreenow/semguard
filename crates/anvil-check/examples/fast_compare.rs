//! Spike: every per-file rule of a project, on every one of its files (or those named),
//! by datafox and by anvil-fast: the same answers, and how long each took.
//! `fast_compare <root> <extension> [file-substring]`
use std::time::{Duration, Instant};

use anvil_cache::Inputs;
use anvil_check::Binding;
use anvil_check::Project;
use anvil_check::files::FileChecks;
use anvil_check::rules::Scope;
use anvil_fast::{Db, Env, Symbols, Val};
use rustc_hash::{FxHashMap, FxHashSet};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().expect("a root"));
    let extension = args.next().expect("an extension");
    let only = args.next();
    let inputs = Inputs::new();
    let project = Project::open(&root, &inputs).expect("opens");
    let output = std::process::Command::new("git")
        .args(["ls-files", &format!("*.{extension}")])
        .current_dir(&root)
        .output()
        .expect("git");
    let files: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|f| only.as_deref().is_none_or(|o| f.contains(o)))
        .map(str::to_owned)
        .collect();
    let running: Vec<_> = project
        .running()
        .into_iter()
        .filter(|rule| matches!(rule.scope, Scope::File(_)))
        .collect();
    let Some(Scope::File(language)) = running.first().map(|r| r.scope) else {
        panic!("no per-file rules")
    };
    let running: Vec<_> = running
        .into_iter()
        .filter(|r| r.scope == Scope::File(language))
        .collect();
    let checks = FileChecks::new(&project.library, &running, language);
    // What the rules read of the library.
    let reads: FxHashSet<String> = running.iter().flat_map(|r| r.relations.iter().cloned()).collect();
    let wanted: FxHashSet<String> = running
        .iter()
        .flat_map(|rule| {
            let own = rule.program.rules.iter().flat_map(|r| r.body.iter());
            let queries = rule.queries.iter().flat_map(|q| q.clauses());
            own.cloned()
                .chain(queries)
                .filter_map(|c| match c {
                    datafox::Clause::Atom(a) | datafox::Clause::Negated(a) => Some(a.predicate),
                    datafox::Clause::Builtin { .. } => None,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let (mut slow, mut fast, mut facts_n) = (Duration::ZERO, Duration::ZERO, 0usize);
    let (mut t_base, mut t_lib) = (Duration::ZERO, Duration::ZERO);
    let mut by_rule: FxHashMap<String, (Duration, Duration)> = FxHashMap::default();
    let (mut same, mut differ, mut unsupported) = (0usize, 0usize, FxHashSet::default());
    let repeat: usize = std::env::var("REPEAT").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let fast_only = std::env::var_os("FAST_ONLY").is_some();
    let datafox_only = std::env::var_os("DATAFOX_ONLY").is_some();
    let extracted: Vec<(String, anvil_graph::FactSet)> = files
        .iter()
        .filter_map(|f| Some((f.clone(), project.file_facts(f, &inputs).ok()?)))
        .collect();
    let all: Vec<&(String, anvil_graph::FactSet)> = (0..repeat).flat_map(|_| extracted.iter()).collect();
    let mut kept_symbols = Symbols::default();
    for (file, facts) in all {
        let facts = facts.clone();
        facts_n += facts.len();
        let t = Instant::now();
        let expected = if fast_only { vec![Vec::new(); running.len()] } else { checks.check(&facts).expect("datafox checks") };
        slow += t.elapsed();
        if datafox_only {
            continue;
        }

        let t = Instant::now();
        // Kept from file to file, as a server would keep it from turn to turn.
        let mut symbols = std::mem::take(&mut kept_symbols);
        let base = Db::of_facts_read(&facts, &mut symbols, &|r| reads.contains(r));
        t_base += t.elapsed();
        let tl = Instant::now();
        let mut env = Env::new(symbols);
        let lib = anvil_fast::evaluate(&project.library.program, &base, &mut env, Some(&wanted))
            .expect("the library");
        t_lib += tl.elapsed();
        let mut got: Vec<Option<Vec<Vec<(String, Val)>>>> = Vec::new();
        for rule in &running {
            let started = Instant::now();
            let answers = anvil_fast::evaluate(&rule.program, &lib, &mut env, None).and_then(|own| {
                anvil_fast::answers(&rule.queries, &rule.variables, &own, &mut env)
            });
            by_rule.entry(rule.name.clone()).or_default().1 += started.elapsed();
            match answers {
                Ok(a) => got.push(Some(a)),
                Err(e) => {
                    unsupported.insert(format!("{}: {}", rule.name, e.0));
                    got.push(None);
                }
            }
        }
        fast += t.elapsed();

        for ((rule, want), got) in running.iter().zip(&expected).zip(&got) {
            let Some(got) = got else { continue };
            let want: FxHashSet<Vec<String>> = want
                .iter()
                .map(|a| {
                    a.bindings
                        .iter()
                        .map(|(n, b)| match b {
                            Binding::Str(s) => format!("{n}={s}"),
                            Binding::Int(i) => format!("{n}={i}"),
                        })
                        .collect()
                })
                .collect();
            let got: FxHashSet<Vec<String>> = got
                .iter()
                .map(|a| {
                    a.iter()
                        .map(|(n, v)| match v {
                            Val::Sym(s) => format!("{n}={}", env.symbols.text(*s)),
                            Val::Int(i) => format!("{n}={i}"),
                        })
                        .collect()
                })
                .collect();
            if want == got {
                same += 1;
            } else {
                differ += 1;
                if differ <= 6 {
                    let missing: Vec<_> = want.difference(&got).take(2).collect();
                    let extra: Vec<_> = got.difference(&want).take(2).collect();
                    println!(
                        "DIFFER {} in {file}: datafox {} anvil-fast {}; missing {missing:?} extra {extra:?}",
                        rule.name,
                        want.len(),
                        got.len()
                    );
                }
            }
        }
        drop(lib);
        drop(base);
        kept_symbols = env.into_symbols();
    }
    for (name, took) in checks.took() {
        if let Some(name) = name.strip_prefix("files.") {
            by_rule.entry(name.to_owned()).or_default().0 += took;
        }
    }
    println!(
        "{} files, {facts_n} facts, {} rules: datafox {:.1} ms, anvil-fast {:.1} ms ({:.1}x); answers same {same}, differ {differ}",
        files.len(),
        running.len(),
        slow.as_secs_f64() * 1e3,
        fast.as_secs_f64() * 1e3,
        slow.as_secs_f64() / fast.as_secs_f64()
    );
    println!("  anvil-fast: loading facts {:.1} ms, library {:.1} ms", t_base.as_secs_f64() * 1e3, t_lib.as_secs_f64() * 1e3);
    for u in &unsupported {
        println!("UNSUPPORTED {u}");
    }
    let mut rows: Vec<_> = by_rule.into_iter().collect();
    rows.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    for (name, (d, f)) in rows.iter().take(6) {
        println!("  {name:<40} datafox {:7.2} ms  anvil-fast {:7.2} ms", d.as_secs_f64() * 1e3, f.as_secs_f64() * 1e3);
    }
}
