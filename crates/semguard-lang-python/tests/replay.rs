//! Replaying what the last check resolved (RFD0020, RFD0021) finds what resolving
//! everything finds: after a body edit, a line added above a declaration, a new function
//! another file calls, a function removed while a call still names it, and a re-export
//! changed; and after any of a thousand and five hundred edits made at random, of
//! declarations, imports (`*` ones too), bodies and modules.

use std::fmt::Write as _;
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::resolve::{Replay, Resolutions};
use semguard_lang_python::Python;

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
        semguard_lang::load::<Python>(root, &FileCache::disabled(), &|_| false, &Inputs::new());
    let mut graph = Graph::new();
    let found = project.resolve_into(&mut graph, replay);
    (facts(&graph), found)
}

#[test]
fn a_replayed_resolution_is_what_resolving_everything_finds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "pyproject.toml", "[project]\nname = \"shop\"\n");
    write(root, "shop/__init__.py", "from .models import User\n");
    write(
        root,
        "shop/models.py",
        "class User:\n    def save(self):\n        return helper()\n\ndef helper():\n    return 1\n",
    );
    write(
        root,
        "shop/views.py",
        "from shop import User\nfrom .models import *\n\ndef view():\n    User().save()\n    return helper()\n",
    );
    write(
        root,
        "app.py",
        "import os\nimport shop\nfrom shop.views import view\n\nshop.User\nview()\nos.path.join(\"a\", \"b\")\n",
    );

    let (found, last) = resolve(root, Replay::From(None));
    assert_eq!(found, resolve(root, Replay::Never).0);
    let mut last = last.unwrap();
    assert_eq!(last.replayed(), 0);

    let edits: [(&str, &str, &str, usize); 5] = [
        (
            "a body edit",
            "shop/views.py",
            "from shop import User\nfrom .models import *\n\ndef view():\n    User().save()\n    helper()\n    return helper()\n",
            3,
        ),
        (
            "a line above every declaration",
            "shop/models.py",
            "\"\"\"Models.\"\"\"\nclass User:\n    def save(self):\n        return helper()\n\ndef helper():\n    return 1\n",
            3,
        ),
        (
            "a new function another file calls",
            "shop/models.py",
            "\"\"\"Models.\"\"\"\nclass User:\n    def save(self):\n        return helper()\n\ndef helper():\n    return extra()\n\ndef extra():\n    return 2\n",
            3,
        ),
        (
            "a function removed while a call names it",
            "shop/models.py",
            "\"\"\"Models.\"\"\"\nclass User:\n    def save(self):\n        return helper()\n\ndef extra():\n    return 2\n",
            2,
        ),
        (
            "a re-export changed",
            "shop/__init__.py",
            "from .models import extra as User\n",
            0,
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

    fn name(&mut self) -> &'static str {
        NAMES[self.below(NAMES.len())]
    }
}

/// Few names, so that files declare, import and call the same ones.
const NAMES: [&str; 6] = ["save", "load", "User", "Order", "helper", "run"];

/// How many modules `pkg` may have, besides its `__init__.py`.
const MODULES: usize = 4;

#[derive(Clone, Debug)]
enum Import {
    /// `from . import {0}`, `as {1}`: what the package binds.
    Package(&'static str, Option<&'static str>),
    /// `from pkg.m{0} import {1}`, or `from .m{0} import {1}` if relative, `as {2}`.
    From(usize, &'static str, Option<&'static str>, bool),
    /// `from pkg.m{0} import *`, or `from .m{0} import *` if relative.
    Star(usize, bool),
    /// `import pkg.m{0}`, `as {1}`.
    Plain(usize, Option<&'static str>),
}

#[derive(Clone, Debug)]
enum Call {
    /// `{0}()`.
    Name(&'static str),
    /// `{0}.{1}()`: a value's method, or an alias's member.
    Member(&'static str, &'static str),
    /// `pkg.m{0}.{1}()`.
    Module(usize, &'static str),
}

#[derive(Clone, Debug)]
enum Decl {
    Function(&'static str, Vec<Call>),
    /// A class and its methods.
    Class(&'static str, Vec<(&'static str, Vec<Call>)>),
}

#[derive(Clone, Debug, Default)]
struct Module {
    /// Lines above everything else: they move every declaration down.
    padding: usize,
    imports: Vec<Import>,
    decls: Vec<Decl>,
}

fn call(rng: &mut Rng) -> Call {
    match rng.below(3) {
        0 => Call::Name(rng.name()),
        1 => Call::Member(rng.name(), rng.name()),
        _ => Call::Module(rng.below(MODULES), rng.name()),
    }
}

fn calls(rng: &mut Rng) -> Vec<Call> {
    (0..rng.below(3)).map(|_| call(rng)).collect()
}

fn import(rng: &mut Rng) -> Import {
    let module = rng.below(MODULES);
    if rng.chance(15) {
        return Import::Package(rng.name(), rng.chance(50).then(|| rng.name()));
    }
    match rng.below(4) {
        0 | 1 => {
            let alias = rng.chance(30).then(|| rng.name());
            Import::From(module, rng.name(), alias, rng.chance(50))
        }
        2 => Import::Star(module, rng.chance(50)),
        _ => Import::Plain(module, rng.chance(50).then(|| rng.name())),
    }
}

fn decl(rng: &mut Rng) -> Decl {
    if rng.chance(40) {
        let methods = (0..rng.below(3))
            .map(|_| (rng.name(), calls(rng)))
            .collect();
        Decl::Class(rng.name(), methods)
    } else {
        Decl::Function(rng.name(), calls(rng))
    }
}

fn module(rng: &mut Rng) -> Module {
    Module {
        padding: 0,
        imports: (0..rng.below(3)).map(|_| import(rng)).collect(),
        decls: (0..=rng.below(3)).map(|_| decl(rng)).collect(),
    }
}

fn render(module: &Module) -> String {
    let mut text = "\"\"\"Pad.\"\"\"\n".repeat(module.padding);
    for import in &module.imports {
        let line = match import {
            Import::Package(name, alias) => {
                let alias = alias.map_or(String::new(), |alias| format!(" as {alias}"));
                format!("from . import {name}{alias}")
            }
            Import::From(m, name, alias, relative) => {
                let from = if *relative {
                    format!(".m{m}")
                } else {
                    format!("pkg.m{m}")
                };
                let alias = alias.map_or(String::new(), |alias| format!(" as {alias}"));
                format!("from {from} import {name}{alias}")
            }
            Import::Star(m, false) => format!("from pkg.m{m} import *"),
            Import::Star(m, true) => format!("from .m{m} import *"),
            Import::Plain(m, alias) => {
                let alias = alias.map_or(String::new(), |alias| format!(" as {alias}"));
                format!("import pkg.m{m}{alias}")
            }
        };
        text.push_str(&line);
        text.push('\n');
    }
    let body = |calls: &[Call], indent: &str| {
        let mut body = String::new();
        for call in calls {
            let line = match call {
                Call::Name(name) => format!("{name}()"),
                Call::Member(on, name) => format!("{on}.{name}()"),
                Call::Module(m, name) => format!("pkg.m{m}.{name}()"),
            };
            writeln!(body, "{indent}{line}").unwrap();
        }
        writeln!(body, "{indent}return 1").unwrap();
        body
    };
    for decl in &module.decls {
        match decl {
            Decl::Function(name, calls) => {
                write!(text, "\ndef {name}():\n{}", body(calls, "    ")).unwrap();
            }
            Decl::Class(name, methods) => {
                writeln!(text, "\nclass {name}:").unwrap();
                if methods.is_empty() {
                    text.push_str("    pass\n");
                }
                for (method, calls) in methods {
                    write!(text, "    def {method}(self):\n{}", body(calls, "        ")).unwrap();
                }
            }
        }
    }
    text
}

/// Changes `modules` as an edit might, and says how.
fn edit(rng: &mut Rng, modules: &mut [Option<Module>]) -> String {
    let at = rng.below(modules.len());
    let Some(module) = &mut modules[at] else {
        modules[at] = Some(self::module(rng));
        return format!("added m{at}");
    };
    match rng.below(10) {
        0 => {
            let position = rng.below(module.decls.len() + 1);
            module.decls.insert(position, decl(rng));
            format!("inserted a declaration in m{at} at {position}")
        }
        1 if !module.decls.is_empty() => {
            let position = rng.below(module.decls.len());
            module.decls.remove(position);
            format!("removed declaration {position} of m{at}")
        }
        2 if !module.decls.is_empty() => {
            let position = rng.below(module.decls.len());
            let name = rng.name();
            match &mut module.decls[position] {
                Decl::Function(old, _) | Decl::Class(old, _) => *old = name,
            }
            format!("renamed declaration {position} of m{at} {name}")
        }
        3 => {
            let classes: Vec<usize> = (0..module.decls.len())
                .filter(|&d| matches!(module.decls[d], Decl::Class(..)))
                .collect();
            if classes.is_empty() {
                return format!("left m{at} as it was");
            }
            let class = classes[rng.below(classes.len())];
            let (name, calls) = (rng.name(), calls(rng));
            if let Decl::Class(_, methods) = &mut module.decls[class] {
                if !methods.is_empty() && rng.chance(50) {
                    methods.remove(rng.below(methods.len()));
                    return format!("removed a method of class {class} of m{at}");
                }
                methods.push((name, calls));
            }
            format!("added a method {name} to class {class} of m{at}")
        }
        4 => {
            module.imports.push(import(rng));
            format!("added an import to m{at}")
        }
        5 if !module.imports.is_empty() => {
            module.imports.remove(rng.below(module.imports.len()));
            format!("removed an import of m{at}")
        }
        6 if !module.decls.is_empty() => {
            let position = rng.below(module.decls.len());
            let new = calls(rng);
            match &mut module.decls[position] {
                Decl::Function(_, calls) => *calls = new,
                Decl::Class(_, methods) => {
                    if let Some((_, calls)) = methods.first_mut() {
                        *calls = new;
                    }
                }
            }
            format!("changed a body of m{at}")
        }
        7 if module.decls.len() > 1 && rng.chance(50) => {
            let first = rng.below(module.decls.len() - 1);
            module.decls.swap(first, first + 1);
            format!("swapped declarations {first} and {} of m{at}", first + 1)
        }
        7 if module.imports.len() > 1 => {
            let first = rng.below(module.imports.len() - 1);
            module.imports.swap(first, first + 1);
            format!("swapped imports {first} and {} of m{at}", first + 1)
        }
        7 => {
            module.padding += 1;
            format!("moved m{at}'s declarations down")
        }
        8 if at > 0 => {
            modules[at] = None;
            format!("deleted m{at}")
        }
        _ => {
            *module = self::module(rng);
            format!("rewrote m{at}")
        }
    }
}

/// Writes the modules there are, and deletes those there aren't.
fn write_modules(root: &Path, modules: &[Option<Module>]) {
    for (at, module) in modules.iter().enumerate() {
        let path = root.join(format!("pkg/m{at}.py"));
        match module {
            Some(module) => write(root, &format!("pkg/m{at}.py"), &render(module)),
            None => {
                let _ = std::fs::remove_file(path);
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
        write(root, "pyproject.toml", "[project]\nname = \"pkg\"\n");
        write(
            root,
            "pkg/__init__.py",
            "from .m0 import *\nfrom .m1 import User\n",
        );
        write(
            root,
            "app.py",
            "import pkg\nfrom pkg.m0 import save\n\npkg.User()\nsave()\npkg.m1.load()\n",
        );
        let mut modules: Vec<Option<Module>> =
            (0..MODULES).map(|_| Some(module(&mut rng))).collect();
        write_modules(root, &modules);
        let (_, mut last) = resolve(root, Replay::From(None));
        let mut done = Vec::new();
        for _ in 0..10 {
            done.push(edit(&mut rng, &mut modules));
            write_modules(root, &modules);
            let (found, next) = resolve(root, Replay::From(last.as_ref()));
            let everything = resolve(root, Replay::Never).0;
            if found != everything {
                let only = |a: &[String], b: &[String]| -> Vec<String> {
                    a.iter().filter(|row| !b.contains(row)).cloned().collect()
                };
                let shown: Vec<String> = modules
                    .iter()
                    .enumerate()
                    .filter_map(|(at, m)| {
                        m.as_ref()
                            .map(|m| format!("== pkg/m{at}.py\n{}", render(m)))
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

/// A project of `pkg/m1.py`, which declares `other`, and these files; and an edit. `app.py`
/// names what the edit changes only through what other modules import.
struct Chain {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    edit: (&'static str, &'static str),
}

const DECLARED: (&str, &str) = (
    "pkg/m1.py",
    "def other():\n    return 1\n\ndef save():\n    return 2\n",
);

const CHAINS: [Chain; 5] = [
    Chain {
        name: "an import of what another module imports",
        files: &[
            ("pkg/m0.py", "from .m1 import save as keep\n"),
            ("app.py", "from pkg.m0 import keep\n\nkeep()\n"),
        ],
        edit: DECLARED,
    },
    Chain {
        name: "an import of what a `*` import brings",
        files: &[
            ("pkg/m2.py", "from .m1 import *\n"),
            ("pkg/m3.py", "from .m2 import save as keep\n"),
            ("app.py", "from pkg.m3 import keep\n\nkeep()\n"),
        ],
        edit: DECLARED,
    },
    Chain {
        name: "an import from the package a module is in",
        files: &[
            ("pkg/__init__.py", "from .m1 import *\n"),
            ("pkg/m2.py", "from . import save as keep\n"),
            ("app.py", "from pkg.m2 import keep\n\nkeep()\n"),
        ],
        edit: DECLARED,
    },
    Chain {
        name: "a module another module imports, appearing",
        files: &[
            ("pkg/m0.py", "import pkg.m9 as keep\n"),
            ("app.py", "from pkg.m0 import keep\n\nprint(keep)\n"),
        ],
        edit: ("pkg/m9.py", "def other():\n    return 9\n"),
    },
    Chain {
        name: "a `*` import changed",
        files: &[
            ("pkg/m4.py", "def save():\n    return 4\n"),
            ("pkg/m2.py", "from .m1 import *\n"),
            ("pkg/m3.py", "from .m2 import save as keep\n"),
            ("app.py", "from pkg.m3 import keep\n\nkeep()\n"),
        ],
        edit: ("pkg/m2.py", "from .m4 import *\n"),
    },
];

#[test]
fn a_replay_follows_what_other_modules_import() {
    for Chain { name, files, edit } in CHAINS {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, "pyproject.toml", "[project]\nname = \"pkg\"\n");
        write(root, "pkg/__init__.py", "");
        write(root, "pkg/m1.py", "def other():\n    return 1\n");
        for (path, text) in files {
            write(root, path, text);
        }
        let (_, last) = resolve(root, Replay::From(None));
        write(root, edit.0, edit.1);
        let (found, _) = resolve(root, Replay::From(last.as_ref()));
        assert_eq!(found, resolve(root, Replay::Never).0, "after {name}");
    }
}
