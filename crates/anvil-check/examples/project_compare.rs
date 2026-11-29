//! Spike: a project's whole-project rules, by datafox and by anvil-fast, over the same
//! facts: the same answers, and how long each took. `project_compare <root> [repeat]`
use std::time::{Duration, Instant};

use anvil_cache::Inputs;
use anvil_check::evaluate::Store;
use anvil_check::rules::Scope;
use anvil_check::{Binding, CacheMode, Project};
use anvil_fast::{Db, Env, Symbols, Val};
use rustc_hash::FxHashSet;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().expect("a root"));
    let repeat: usize = args.next().map_or(5, |n| n.parse().expect("a number"));
    let inputs = Inputs::new();
    let project = Project::open(&root, &inputs).expect("opens");
    let analysis = project.analyze(&CacheMode::Disabled, &inputs).expect("analyzes");
    if analysis.db.is_some() {
        println!("(TypeScript's facts are in a database: only those in memory are compared)");
    }
    let facts = &analysis.facts;
    let rules: Vec<_> = project
        .running()
        .into_iter()
        .filter(|r| r.scope == Scope::Project)
        .collect();
    let reads: FxHashSet<String> = rules.iter().flat_map(|r| r.relations.iter().cloned()).collect();
    let wanted: FxHashSet<String> = rules
        .iter()
        .flat_map(|rule| {
            let own = rule.program.rules.iter().flat_map(|r| r.body.iter()).cloned();
            own.chain(rule.queries.iter().flat_map(|q| q.clauses()))
                .filter_map(|c| match c {
                    datafox::Clause::Atom(a) | datafox::Clause::Negated(a) => Some(a.predicate),
                    datafox::Clause::Builtin { .. } => None,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let (mut slow, mut fast) = (Duration::MAX, Duration::MAX);
    let mut expected = Vec::new();
    let mut got = Vec::new();
    let mut env_kept = None;
    let mut slowest: Vec<(String, Duration, Duration)> = rules.iter().map(|r| (r.name.clone(), Duration::MAX, Duration::MAX)).collect();
    for _ in 0..repeat {
        let t = Instant::now();
        let mut store = Store::new(facts, &rules, None);
        store.evaluate_library(&project.library, &rules).expect("library");
        expected = rules
            .iter()
            .enumerate()
            .map(|(at, r)| {
                let s = Instant::now();
                let a = store.answers(r).expect("answers");
                slowest[at].1 = slowest[at].1.min(s.elapsed());
                a
            })
            .collect();
        slow = slow.min(t.elapsed());

        let t = Instant::now();
        let mut symbols = Symbols::default();
        let base = Db::of_facts_read(facts, &mut symbols, &|r| reads.contains(r));
        let mut env = Env::new(symbols);
        let lib = anvil_fast::evaluate(&project.library.program, &base, &mut env, Some(&wanted)).expect("library");
        got = rules
            .iter()
            .enumerate()
            .map(|(at, r)| {
                let s = Instant::now();
                let a = anvil_fast::evaluate(&r.program, &lib, &mut env, None)
                    .and_then(|own| anvil_fast::answers(&r.queries, &r.variables, &own, &mut env));
                slowest[at].2 = slowest[at].2.min(s.elapsed());
                a
            })
            .collect::<Vec<_>>();
        fast = fast.min(t.elapsed());
        drop(lib);
        drop(base);
        env_kept = Some(env);
    }
    let env = env_kept.expect("ran");
    let (mut same, mut differ) = (0, 0);
    for ((rule, want), got) in rules.iter().zip(&expected).zip(&got) {
        let got = match got {
            Ok(g) => g,
            Err(e) => {
                println!("UNSUPPORTED {}: {}", rule.name, e.0);
                continue;
            }
        };
        let want: FxHashSet<Vec<String>> = want
            .iter()
            .map(|a| a.iter().map(|(n, b)| match b {
                Binding::Str(s) => format!("{n}={s}"),
                Binding::Int(i) => format!("{n}={i}"),
            }).collect())
            .collect();
        let got: FxHashSet<Vec<String>> = got
            .iter()
            .map(|a| a.iter().map(|(n, v)| match v {
                Val::Sym(s) => format!("{n}={}", env.symbols.text(*s)),
                Val::Int(i) => format!("{n}={i}"),
            }).collect())
            .collect();
        if want == got {
            same += 1;
        } else {
            differ += 1;
            println!("DIFFER {}: datafox {} anvil-fast {}", rule.name, want.len(), got.len());
        }
    }
    println!(
        "{} facts, {} project rules: datafox {:.1} ms, anvil-fast {:.1} ms ({:.1}x), best of {repeat}; same {same}, differ {differ}",
        facts.len(),
        rules.len(),
        slow.as_secs_f64() * 1e3,
        fast.as_secs_f64() * 1e3,
        slow.as_secs_f64() / fast.as_secs_f64()
    );
    slowest.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, d, f) in slowest.iter().take(5) {
        println!("  {name:<40} datafox {:7.2} ms  anvil-fast {:7.2} ms", d.as_secs_f64() * 1e3, f.as_secs_f64() * 1e3);
    }
}
