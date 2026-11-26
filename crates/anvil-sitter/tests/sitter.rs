//! Swift and C# summaries, resolution, and a file's facts against the project's.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_sitter::summary::{DeclKind, NameUse};
use anvil_sitter::{Languages, Project, csharp, swift};

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn load(root: &Path) -> Project {
    let languages = Languages {
        swift: true,
        csharp: true,
    };
    anvil_sitter::load(
        root,
        &FileCache::disabled(),
        &|_| false,
        &Inputs::new(),
        languages,
    )
}

fn text(value: &FactValue) -> String {
    match value {
        FactValue::Str(text) => text.to_string(),
        FactValue::Int(n) => n.to_string(),
    }
}

/// `relation`'s rows, each as `a b c`, sorted.
fn rows(facts: &anvil_graph::FactSet, relation: &str) -> Vec<String> {
    let mut rows: Vec<String> = facts
        .get(relation)
        .iter()
        .map(|row| row.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect();
    rows.sort();
    rows
}

#[test]
fn a_swift_summary_has_its_declarations_names_and_patterns() {
    let summary = swift::summarize(
        "import Models\n\nstruct Box<T>: Equatable {\n    var items: [T] = []\n    mutating func add(_ item: T) {\n        if items.isEmpty { if true { items.append(item) } }\n    }\n}\nenum Kind { case a, b(Int) }\nlet shared = Box<Int>()\nfunc main() { let x = shared.items.first!; try! run(x as! Int) }\n",
    );
    let decls: Vec<(DeclKind, &str, Option<u32>)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str(), d.parent))
        .collect();
    assert_eq!(
        decls,
        [
            (DeclKind::Struct, "Box", None),
            (DeclKind::Property, "items", Some(0)),
            (DeclKind::Method, "add", Some(0)),
            (DeclKind::Enum, "Kind", None),
            (DeclKind::Variant, "a", Some(3)),
            (DeclKind::Variant, "b", Some(3)),
            (DeclKind::Variable, "shared", None),
            (DeclKind::Function, "main", None),
        ]
    );
    assert_eq!(summary.decls[2].nesting, 2, "an `if` in an `if`");
    assert_eq!(summary.decls[2].modifiers, ["mutating"]);
    let sites: Vec<&str> = summary.sites.iter().map(|s| s.kind.as_str()).collect();
    assert_eq!(sites, ["force_unwrap", "force_try", "force_cast"]);
    let inherits: Vec<&[String]> = summary
        .refs
        .iter()
        .filter(|r| r.kind == NameUse::Inherit)
        .map(|r| r.path.as_slice())
        .collect();
    assert_eq!(inherits, [["Equatable".to_owned()]]);
    assert!(
        summary
            .refs
            .iter()
            .any(|r| r.path == ["run"] && r.kind == NameUse::Call),
        "{:?}",
        summary.refs
    );
    assert!(
        !summary
            .refs
            .iter()
            .any(|r| r.path.first().is_some_and(|p| p == "x" || p == "item")),
        "locals aren't names of the project's: {:?}",
        summary.refs
    );
    assert_eq!(summary.imports[0].path, ["Models"]);
}

#[test]
fn a_csharp_summary_has_its_declarations_names_and_patterns() {
    let summary = csharp::summarize(
        "using System;\nusing static System.Math;\n\nnamespace App.Services\n{\n    public partial class Saver : ISaver\n    {\n        private readonly IStore _store, _backup;\n        public Saver(IStore store) { _store = store; }\n        public async void Fire() { var r = _store.LoadAsync().Result; }\n        // TODO: retry\n        public int Count => 0;\n    }\n}\n",
    );
    let decls: Vec<(DeclKind, &str)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str()))
        .collect();
    assert_eq!(
        decls,
        [
            (DeclKind::Class, "Saver"),
            (DeclKind::Field, "_store"),
            (DeclKind::Field, "_backup"),
            (DeclKind::Constructor, "Saver"),
            (DeclKind::Method, "Fire"),
            (DeclKind::Property, "Count"),
        ]
    );
    assert_eq!(summary.decls[0].namespace.as_deref(), Some("App.Services"));
    assert_eq!(summary.decls[0].modifiers, ["public", "partial"]);
    let sites: Vec<&str> = summary.sites.iter().map(|s| s.kind.as_str()).collect();
    assert_eq!(sites, ["async_void", "sync_over_async"]);
    assert_eq!(summary.imports.len(), 2);
    assert!(summary.imports[1].is_static);
    assert_eq!(summary.comments[0].text, "TODO: retry");
}

#[test]
fn a_files_facts_name_its_symbols_as_the_projects_do() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "Sources/A/A.swift",
        "struct A { func f() {} func f(_ x: Int) {} }\n",
    );
    write(
        root,
        "Sources/A/A+B.swift",
        "extension A { func g() { f() } }\n",
    );
    write(root, "src/X/X.csproj", "<Project />\n");
    write(
        root,
        "src/X/Y.cs",
        "namespace X;\nclass Y { void M() {} void M(int a) {} class Z {} }\n",
    );
    let project = load(root);
    let mut graph = Graph::new();
    project.resolve_into(&mut graph);
    let all = core_facts(&graph).facts;
    for source in &project.sources {
        let facts = source.facts();
        for relation in anvil_sitter::facts::OF_A_FILE {
            let project_rows = rows(&all, relation);
            for row in rows(&facts, relation) {
                assert!(
                    project_rows.contains(&row),
                    "{}: {relation} {row} isn't the project's",
                    source.name
                );
            }
        }
    }
    let symbols = rows(&all, "symbol");
    assert!(
        symbols.contains(&"Sources/A/A.swift#A.f #2 method f".to_owned()),
        "{symbols:?}"
    );
    assert!(
        symbols.contains(&"src/X/Y.cs#Y.Z class Z".to_owned()),
        "{symbols:?}"
    );
}

#[test]
fn names_resolve_through_extensions_imports_and_namespaces() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "Sources/Core/Store.swift",
        "public protocol Store { func save() }\npublic struct Config { public static let shared = Config() }\n",
    );
    write(
        root,
        "Sources/Core/Store+Log.swift",
        "extension Config { public func log() {} }\n",
    );
    write(
        root,
        "Sources/App/App.swift",
        "import Core\n\nfinal class Disk: Store {\n    func save() { Config.shared.log(); Core.Config.shared.log() }\n}\n",
    );
    write(root, "src/Lib/Lib.csproj", "<Project />\n");
    write(
        root,
        "src/Lib/Json.cs",
        "namespace Lib.Text { public static class Json { public static string Write(object o) => \"\"; } }\n",
    );
    write(
        root,
        "src/Lib/Use.cs",
        "using Lib.Text;\nusing static Lib.Text.Json;\nnamespace Lib.App { class Use { void M() { Json.Write(1); Write(2); Lib.Text.Json.Write(3); System.Console.WriteLine(); } } }\n",
    );
    let project = load(root);
    let mut graph = Graph::new();
    project.resolve_into(&mut graph);
    let refs = rows(&core_facts(&graph).facts, "ref");
    let expected = [
        "Sources/App/App.swift swift:Sources/Core use Sources/App/App.swift 1",
        "Sources/App/App.swift#Disk Sources/Core/Store.swift#Store impl Sources/App/App.swift 3",
        "Sources/App/App.swift#Disk.save Sources/Core/Store.swift#Config.shared value Sources/App/App.swift 4",
        "Sources/App/App.swift#Disk.save Sources/Core/Store+Log.swift#Config.log method Sources/App/App.swift 4",
        "src/Lib/Use.cs#Use.M src/Lib/Json.cs#Json.Write call src/Lib/Use.cs 3",
        "src/Lib/Use.cs#Use.M System.Console.WriteLine call src/Lib/Use.cs 3",
    ];
    for row in expected {
        assert!(refs.contains(&row.to_owned()), "{row} not in {refs:#?}");
    }
}
