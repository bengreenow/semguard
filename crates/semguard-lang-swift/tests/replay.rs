//! Replaying what the last check resolved (RFD0020, RFD0021) finds what resolving
//! everything finds, in Swift, whose files see their whole module and what they import:
//! after a body edit, a line added above a declaration, a new function another file calls,
//! a function removed while a call still names it, an import changed, and two types
//! swapped; and after any of a thousand and five hundred edits made at random, of
//! declarations, members, imports, bodies and files in two modules.

use std::fmt::Write as _;
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::resolve::{Replay, Resolutions};
use semguard_lang_swift::Swift;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn text(value: &FactValue) -> String {
    match value {
        FactValue::Str(text) => text.to_string(),
        FactValue::Int(n) => n.to_string(),
    }
}

/// Every core fact of `graph`, each as `relation a b c`, sorted.
fn facts(graph: &Graph) -> Vec<String> {
    let facts = core_facts(graph).facts;
    let mut rows: Vec<String> = facts
        .relations()
        .flat_map(|(relation, rows)| {
            rows.iter().map(move |row| {
                let row: Vec<String> = row.iter().map(text).collect();
                format!("{relation} {}", row.join(" "))
            })
        })
        .collect();
    rows.sort();
    rows
}

/// The project's facts, resolved as `replay` says, and what it found.
fn resolve(root: &Path, replay: Replay<'_>) -> (Vec<String>, Option<Resolutions>) {
    let project =
        semguard_lang::load::<Swift>(root, &FileCache::disabled(), &|_| false, &Inputs::new());
    let mut graph = Graph::new();
    let found = project.resolve_into(&mut graph, replay);
    (facts(&graph), found)
}

#[test]
fn a_replayed_resolution_is_what_resolving_everything_finds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    // A file of the project too: it's replayed with the others.
    write(root, "Package.swift", "// swift-tools-version:5.9\n");
    write(
        root,
        "Sources/App/User.swift",
        "struct User {\n    func save() { log() }\n}\n",
    );
    write(root, "Sources/App/Log.swift", "func log() {}\n");
    write(
        root,
        "Sources/App/main.swift",
        "import Foundation\n\nlet user = User()\nuser.save()\nlet url = URL(string: \"x\")\n",
    );

    let (found, last) = resolve(root, Replay::From(None));
    assert_eq!(found, resolve(root, Replay::Never).0);
    let mut last = last.unwrap();

    let edits: [(&str, &str, &str, usize); 8] = [
        (
            "a body edit",
            "Sources/App/User.swift",
            "struct User {\n    func save() { log(); log() }\n}\n",
            3,
        ),
        (
            "a line above every declaration",
            "Sources/App/Log.swift",
            "// Logs.\nfunc log() {}\n",
            3,
        ),
        (
            "a new function another file calls",
            "Sources/App/Log.swift",
            "// Logs.\nfunc log() { flush() }\nfunc flush() {}\n",
            3,
        ),
        (
            "a function removed while a call names it",
            "Sources/App/Log.swift",
            "// Logs.\nfunc flush() {}\n",
            2,
        ),
        (
            "an import changed",
            "Sources/App/main.swift",
            "import Dispatch\n\nlet user = User()\nuser.save()\nlet url = URL(string: \"x\")\n",
            3,
        ),
        (
            "a call qualified by its type",
            "Sources/App/main.swift",
            "import Dispatch\n\nlet user = User()\nuser.save()\nUser.save()\n",
            3,
        ),
        (
            "a second type with a method of that name",
            "Sources/App/User.swift",
            "struct User {\n    func save() { log() }\n}\n\nstruct Order {\n    func save() {}\n}\n",
            2,
        ),
        (
            // Each `save` is what it is by its type: replayed by what they are alone,
            // `User.save()` would end in `Order`'s.
            "the two types swapped",
            "Sources/App/User.swift",
            "struct Order {\n    func save() {}\n}\n\nstruct User {\n    func save() { log() }\n}\n",
            2,
        ),
    ];
    for (edit, path, text, replayed) in edits {
        write(root, path, text);
        let (found, next) = resolve(root, Replay::From(Some(&last)));
        assert_eq!(found, resolve(root, Replay::Never).0, "after {edit}");
        let next = next.unwrap();
        assert_eq!(next.replayed(), replayed, "files replayed after {edit}");
        last = next;
    }
}

/// A deterministic generator: the same seed makes the same projects and edits.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap()
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick(&mut self, from: &'static [&'static str]) -> &'static str {
        from[self.below(from.len())]
    }
}

/// Few names, so that files declare, extend and call the same ones.
const TYPES: &[&str] = &["User", "Order", "Log"];
const FUNCTIONS: &[&str] = &["save", "load", "log", "make"];
const UNITS: &[&str] = &["App", "Lib"];

/// How many files the project may have: each in `UNITS[at % 2]`.
const FILES: usize = 4;

#[derive(Clone, Debug)]
enum Call {
    /// `{0}()`.
    Bare(&'static str),
    /// `{0}.{1}()`: a type's, or a module's.
    On(&'static str, &'static str),
    /// `x.{0}()`: a value's method.
    Value(&'static str),
}

#[derive(Clone, Debug)]
enum Decl {
    Function(&'static str, Vec<Call>),
    Variable(&'static str),
    /// `struct`, `class` or `extension`, its name, and its methods.
    Type(&'static str, &'static str, Vec<(&'static str, Vec<Call>)>),
}

#[derive(Clone, Debug)]
struct Source {
    padding: usize,
    imports: Vec<&'static str>,
    decls: Vec<Decl>,
}

fn call(rng: &mut Rng) -> Call {
    match rng.below(3) {
        0 => Call::Bare(rng.pick(FUNCTIONS)),
        1 => {
            let on = if rng.chance(70) {
                rng.pick(TYPES)
            } else {
                rng.pick(UNITS)
            };
            Call::On(on, rng.pick(FUNCTIONS))
        }
        _ => Call::Value(rng.pick(FUNCTIONS)),
    }
}

fn calls(rng: &mut Rng) -> Vec<Call> {
    (0..rng.below(3)).map(|_| call(rng)).collect()
}

fn decl(rng: &mut Rng) -> Decl {
    match rng.below(5) {
        0 | 1 => Decl::Function(rng.pick(FUNCTIONS), calls(rng)),
        2 => Decl::Variable(rng.pick(FUNCTIONS)),
        _ => {
            let what = rng.pick(&["struct", "class", "extension"]);
            let methods = (0..rng.below(3))
                .map(|_| (rng.pick(FUNCTIONS), calls(rng)))
                .collect();
            Decl::Type(what, rng.pick(TYPES), methods)
        }
    }
}

fn source(rng: &mut Rng) -> Source {
    Source {
        padding: 0,
        imports: (0..rng.below(2))
            .map(|_| rng.pick(&["Lib", "App", "Foundation"]))
            .collect(),
        decls: (0..=rng.below(3)).map(|_| decl(rng)).collect(),
    }
}

fn render(source: &Source) -> String {
    let mut text = "// Pad.\n".repeat(source.padding);
    for import in &source.imports {
        writeln!(text, "import {import}").unwrap();
    }
    let body = |calls: &[Call]| -> String {
        let calls: Vec<String> = calls
            .iter()
            .map(|call| match call {
                Call::Bare(name) => format!("{name}()"),
                Call::On(on, name) => format!("{on}.{name}()"),
                Call::Value(name) => format!("x.{name}()"),
            })
            .collect();
        calls.join("; ")
    };
    for decl in &source.decls {
        match decl {
            Decl::Function(name, calls) => {
                writeln!(text, "\nfunc {name}() {{ {} }}", body(calls)).unwrap();
            }
            Decl::Variable(name) => writeln!(text, "\nlet {name} = 1").unwrap(),
            Decl::Type(what, name, methods) => {
                writeln!(text, "\n{what} {name} {{").unwrap();
                for (method, calls) in methods {
                    writeln!(text, "    func {method}() {{ {} }}", body(calls)).unwrap();
                }
                text.push_str("}\n");
            }
        }
    }
    text
}

/// Changes `sources` as an edit might, and says how.
fn edit(rng: &mut Rng, sources: &mut [Option<Source>]) -> String {
    let at = rng.below(sources.len());
    let Some(source) = &mut sources[at] else {
        sources[at] = Some(self::source(rng));
        return format!("added F{at}");
    };
    match rng.below(10) {
        0 => {
            let position = rng.below(source.decls.len() + 1);
            source.decls.insert(position, decl(rng));
            format!("inserted a declaration in F{at} at {position}")
        }
        1 if source.decls.len() > 1 => {
            let position = rng.below(source.decls.len());
            source.decls.remove(position);
            format!("removed declaration {position} of F{at}")
        }
        2 => {
            let position = rng.below(source.decls.len());
            let renamed = match &mut source.decls[position] {
                Decl::Function(name, _) | Decl::Variable(name) => {
                    *name = rng.pick(FUNCTIONS);
                    *name
                }
                Decl::Type(_, name, _) => {
                    *name = rng.pick(TYPES);
                    *name
                }
            };
            format!("renamed declaration {position} of F{at} {renamed}")
        }
        3 => {
            let types: Vec<usize> = (0..source.decls.len())
                .filter(|&d| matches!(source.decls[d], Decl::Type(..)))
                .collect();
            if types.is_empty() {
                return format!("left F{at} as it was");
            }
            let ty = types[rng.below(types.len())];
            let (name, calls) = (rng.pick(FUNCTIONS), calls(rng));
            if let Decl::Type(_, _, methods) = &mut source.decls[ty] {
                if !methods.is_empty() && rng.chance(50) {
                    methods.remove(rng.below(methods.len()));
                    return format!("removed a method of type {ty} of F{at}");
                }
                let position = rng.below(methods.len() + 1);
                methods.insert(position, (name, calls));
            }
            format!("inserted a method {name} in type {ty} of F{at}")
        }
        4 => {
            source.imports.push(rng.pick(&["Lib", "App", "Foundation"]));
            format!("added an import to F{at}")
        }
        5 if !source.imports.is_empty() => {
            source.imports.remove(rng.below(source.imports.len()));
            format!("removed an import of F{at}")
        }
        6 => {
            let position = rng.below(source.decls.len());
            let new = calls(rng);
            match &mut source.decls[position] {
                Decl::Function(_, calls) => *calls = new,
                Decl::Variable(_) => {}
                Decl::Type(_, _, methods) => {
                    if let Some((_, calls)) = methods.first_mut() {
                        *calls = new;
                    }
                }
            }
            format!("changed a body of F{at}")
        }
        7 if source.decls.len() > 1 && rng.chance(50) => {
            let first = rng.below(source.decls.len() - 1);
            source.decls.swap(first, first + 1);
            format!("swapped declarations {first} and {} of F{at}", first + 1)
        }
        7 => {
            source.padding += 1;
            format!("moved F{at}'s declarations down")
        }
        _ if at > 0 && rng.chance(50) => {
            sources[at] = None;
            format!("deleted F{at}")
        }
        _ => {
            *source = self::source(rng);
            format!("rewrote F{at}")
        }
    }
}

/// Writes the files there are, and deletes those there aren't.
fn write_sources(root: &Path, sources: &[Option<Source>]) {
    for (at, source) in sources.iter().enumerate() {
        let path = format!("Sources/{}/F{at}.swift", UNITS[at % 2]);
        match source {
            Some(source) => write(root, &path, &render(source)),
            None => {
                let _ = std::fs::remove_file(root.join(path));
            }
        }
    }
}

#[test]
fn a_replay_after_any_edit_is_what_resolving_everything_finds() {
    for seed in 1..=150_u64 {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        write(root, "Package.swift", "// swift-tools-version:5.9\n");
        let mut sources: Vec<Option<Source>> = (0..FILES).map(|_| Some(source(&mut rng))).collect();
        write_sources(root, &sources);
        let (_, mut last) = resolve(root, Replay::From(None));
        let mut done = Vec::new();
        for _ in 0..10 {
            done.push(edit(&mut rng, &mut sources));
            write_sources(root, &sources);
            let (found, next) = resolve(root, Replay::From(last.as_ref()));
            let everything = resolve(root, Replay::Never).0;
            if found != everything {
                let only = |a: &[String], b: &[String]| -> Vec<String> {
                    a.iter().filter(|row| !b.contains(row)).cloned().collect()
                };
                let shown: Vec<String> = sources
                    .iter()
                    .enumerate()
                    .filter_map(|(at, s)| {
                        s.as_ref().map(|s| format!("== F{at}.swift\n{}", render(s)))
                    })
                    .collect();
                panic!(
                    "seed {seed}, after {done:?}:\nonly replayed: {:#?}\nonly resolved: {:#?}\n{}",
                    only(&found, &everything),
                    only(&everything, &found),
                    shown.join("\n"),
                );
            }
            last = next;
        }
    }
}
