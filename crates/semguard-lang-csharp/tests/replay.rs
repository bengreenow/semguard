//! Replaying what the last check resolved (RFD0020, RFD0021) finds what resolving
//! everything finds, in C#, whose names are looked up in namespaces and their `using`s:
//! after a body edit, a line added above a declaration, a new method another file calls, a
//! method removed while a call still names it, and a `using` changed; and after any of a
//! thousand and five hundred edits made at random, of types, members, `using`s, bodies,
//! namespaces and files.

use std::fmt::Write as _;
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::resolve::{Replay, Resolutions};
use semguard_lang_csharp::CSharp;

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
        semguard_lang::load::<CSharp>(root, &FileCache::disabled(), &|_| false, &Inputs::new());
    let mut graph = Graph::new();
    let found = project.resolve_into(&mut graph, replay);
    (facts(&graph), found)
}

#[test]
fn a_replayed_resolution_is_what_resolving_everything_finds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "src/App/App.csproj", "<Project />\n");
    write(
        root,
        "src/App/Models/User.cs",
        "namespace App.Models;\n\npublic partial class User\n{\n    public void Save() { App.Log.Write(); }\n}\n",
    );
    write(
        root,
        "src/App/Log.cs",
        "namespace App;\n\npublic static class Log\n{\n    public static void Write() { }\n}\n",
    );
    write(
        root,
        "src/App/Program.cs",
        "using App.Models;\n\nnamespace App;\n\nclass Program\n{\n    static void Main() { new User().Save(); System.Console.WriteLine(); }\n}\n",
    );

    let (found, last) = resolve(root, Replay::From(None));
    assert_eq!(found, resolve(root, Replay::Never).0);
    let mut last = last.unwrap();

    let edits: [(&str, &str, &str, usize); 5] = [
        (
            "a body edit",
            "src/App/Program.cs",
            "using App.Models;\n\nnamespace App;\n\nclass Program\n{\n    static void Main() { new User().Save(); Log.Write(); System.Console.WriteLine(); }\n}\n",
            2,
        ),
        (
            "a line above every declaration",
            "src/App/Log.cs",
            "// Logs.\nnamespace App;\n\npublic static class Log\n{\n    public static void Write() { }\n}\n",
            2,
        ),
        (
            "a new method another file calls",
            "src/App/Log.cs",
            "// Logs.\nnamespace App;\n\npublic static class Log\n{\n    public static void Write() { Flush(); }\n    public static void Flush() { }\n}\n",
            2,
        ),
        (
            "a method removed while a call names it",
            "src/App/Log.cs",
            "// Logs.\nnamespace App;\n\npublic static class Log\n{\n    public static void Flush() { }\n}\n",
            0,
        ),
        (
            "a using changed",
            "src/App/Program.cs",
            "using App;\n\nnamespace App;\n\nclass Program\n{\n    static void Main() { new User().Save(); Log.Write(); System.Console.WriteLine(); }\n}\n",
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

/// Few names, so that files declare, use and call the same ones.
const TYPES: &[&str] = &["User", "Log", "Order"];
const METHODS: &[&str] = &["Save", "Write", "Load"];
const NAMESPACES: &[&str] = &["App", "App.Models", "App.Core", "App.Models.Deep", "Other"];

/// How many files the project may have.
const FILES: usize = 4;

#[derive(Clone, Debug)]
enum Using {
    /// `using {0};`.
    Namespace(&'static str),
    /// `using static {0}.{1};`.
    Static(&'static str, &'static str),
    /// `using {0} = {1};`.
    Alias(&'static str, &'static str),
}

#[derive(Clone, Debug)]
enum Call {
    /// `{0}();`.
    Bare(&'static str),
    /// `{0}.{1}();`: a type's, an alias's, or a namespace's.
    On(&'static str, &'static str),
    /// `{0}.{1}.{2}();`.
    Qualified(&'static str, &'static str, &'static str),
    /// `x.{0}();`: a value's method.
    Value(&'static str),
}

#[derive(Clone, Debug)]
struct Class {
    name: &'static str,
    partial: bool,
    methods: Vec<(&'static str, Vec<Call>)>,
}

#[derive(Clone, Debug)]
struct Source {
    padding: usize,
    usings: Vec<Using>,
    namespace: &'static str,
    classes: Vec<Class>,
}

fn call(rng: &mut Rng) -> Call {
    match rng.below(4) {
        0 => Call::Bare(rng.pick(METHODS)),
        1 => {
            let on = if rng.chance(70) {
                rng.pick(TYPES)
            } else {
                rng.pick(&["Models", "Core", "M"])
            };
            Call::On(on, rng.pick(METHODS))
        }
        2 => Call::Qualified(
            rng.pick(&["Models", "Core", "Deep"]),
            rng.pick(TYPES),
            rng.pick(METHODS),
        ),
        _ => Call::Value(rng.pick(METHODS)),
    }
}

fn class(rng: &mut Rng) -> Class {
    Class {
        name: rng.pick(TYPES),
        partial: rng.chance(50),
        methods: (0..rng.below(3))
            .map(|_| {
                (
                    rng.pick(METHODS),
                    (0..rng.below(3)).map(|_| call(rng)).collect(),
                )
            })
            .collect(),
    }
}

fn using(rng: &mut Rng) -> Using {
    match rng.below(3) {
        0 => Using::Namespace(rng.pick(NAMESPACES)),
        1 => Using::Static(rng.pick(NAMESPACES), rng.pick(TYPES)),
        _ => Using::Alias(rng.pick(&["M", "Core"]), rng.pick(NAMESPACES)),
    }
}

fn source(rng: &mut Rng) -> Source {
    Source {
        padding: 0,
        usings: (0..rng.below(3)).map(|_| using(rng)).collect(),
        namespace: rng.pick(NAMESPACES),
        classes: (0..=rng.below(2)).map(|_| class(rng)).collect(),
    }
}

fn render(source: &Source) -> String {
    let mut text = "// Pad.\n".repeat(source.padding);
    for using in &source.usings {
        let line = match using {
            Using::Namespace(namespace) => format!("using {namespace};"),
            Using::Static(namespace, ty) => format!("using static {namespace}.{ty};"),
            Using::Alias(alias, namespace) => format!("using {alias} = {namespace};"),
        };
        text.push_str(&line);
        text.push('\n');
    }
    writeln!(text, "\nnamespace {};", source.namespace).unwrap();
    for class in &source.classes {
        let partial = if class.partial { "partial " } else { "" };
        writeln!(text, "\npublic {partial}class {}\n{{", class.name).unwrap();
        for (method, calls) in &class.methods {
            let body: Vec<String> = calls
                .iter()
                .map(|call| match call {
                    Call::Bare(name) => format!("{name}();"),
                    Call::On(on, name) => format!("{on}.{name}();"),
                    Call::Qualified(a, b, name) => format!("{a}.{b}.{name}();"),
                    Call::Value(name) => format!("x.{name}();"),
                })
                .collect();
            let body = body.join(" ");
            writeln!(text, "    public static void {method}() {{ {body} }}").unwrap();
        }
        text.push_str("}\n");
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
            let position = rng.below(source.classes.len() + 1);
            source.classes.insert(position, class(rng));
            format!("inserted a class in F{at} at {position}")
        }
        1 if source.classes.len() > 1 => {
            source.classes.remove(rng.below(source.classes.len()));
            format!("removed a class of F{at}")
        }
        2 => {
            let class = rng.below(source.classes.len());
            let name = rng.pick(TYPES);
            source.classes[class].name = name;
            format!("renamed class {class} of F{at} {name}")
        }
        3 => {
            let class = rng.below(source.classes.len());
            let methods = &mut source.classes[class].methods;
            if !methods.is_empty() && rng.chance(50) {
                methods.remove(rng.below(methods.len()));
                return format!("removed a method of class {class} of F{at}");
            }
            let position = rng.below(methods.len() + 1);
            methods.insert(position, (rng.pick(METHODS), vec![call(rng)]));
            format!("inserted a method in class {class} of F{at}")
        }
        4 => {
            source.usings.push(using(rng));
            format!("added a using to F{at}")
        }
        5 if !source.usings.is_empty() => {
            source.usings.remove(rng.below(source.usings.len()));
            format!("removed a using of F{at}")
        }
        6 => {
            let class = rng.below(source.classes.len());
            if let Some((_, calls)) = source.classes[class].methods.first_mut() {
                *calls = (0..=rng.below(2)).map(|_| call(rng)).collect();
            }
            format!("changed a body of F{at}")
        }
        7 if source.classes.len() > 1 && rng.chance(50) => {
            source.classes.swap(0, 1);
            format!("swapped classes 0 and 1 of F{at}")
        }
        7 => {
            source.padding += 1;
            format!("moved F{at}'s declarations down")
        }
        8 => {
            let namespace = rng.pick(NAMESPACES);
            source.namespace = namespace;
            format!("moved F{at} to {namespace}")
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
        let path = format!("src/App/F{at}.cs");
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
        write(root, "src/App/App.csproj", "<Project />\n");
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
                    .filter_map(|(at, s)| s.as_ref().map(|s| format!("== F{at}.cs\n{}", render(s))))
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
