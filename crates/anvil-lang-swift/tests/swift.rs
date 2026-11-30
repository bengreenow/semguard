//! Swift summaries, resolution, and a file's facts against the project's.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::summary::{DeclKind, NameUse};
use anvil_lang::{Frontend, Project};
use anvil_lang_swift::Swift as FRONTEND;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn load(root: &Path) -> Project<FRONTEND> {
    anvil_lang::load(root, &FileCache::disabled(), &|_| false, &Inputs::new())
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

/// Every row of a file's core facts is the project's.
fn files_facts_are_the_projects(project: &Project<FRONTEND>) -> Vec<String> {
    let mut graph = Graph::new();
    project.resolve_into(&mut graph, anvil_lang::resolve::Replay::Never);
    let all = core_facts(&graph).facts;
    for source in &project.sources {
        let facts = source.facts();
        for relation in anvil_lang::facts::OF_A_FILE {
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
    rows(&all, "symbol")
}

fn refs(project: &Project<FRONTEND>) -> Vec<String> {
    let mut graph = Graph::new();
    project.resolve_into(&mut graph, anvil_lang::resolve::Replay::Never);
    rows(&core_facts(&graph).facts, "ref")
}

#[test]
fn a_swift_summary_has_its_declarations_names_and_patterns() {
    let summary = FRONTEND::summarize(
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
    let sites: Vec<String> = summary.sites.iter().map(written).collect();
    assert_eq!(
        sites,
        [
            "type_annotation@4 type=type_annotation:: [T]/1",
            "if@6",
            "if@6 in 1",
            "call@6 name=simple_identifier:append/0 in 2",
            "force_unwrap@11",
            "try@11 operator=try_operator:try!/0",
            "call@11 name=simple_identifier:run/0",
            "cast@11 operator=as_operator:as!/0 in 6",
        ]
    );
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
    let symbols = files_facts_are_the_projects(&load(root));
    assert!(
        symbols.contains(&"Sources/A/A.swift#A.f #2 method f".to_owned()),
        "{symbols:?}"
    );
}

#[test]
fn names_resolve_through_extensions_and_imports() {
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
    let refs = refs(&load(root));
    let expected = [
        "Sources/App/App.swift swift:Sources/Core use Sources/App/App.swift 1",
        "Sources/App/App.swift#Disk Sources/Core/Store.swift#Store impl Sources/App/App.swift 3",
        "Sources/App/App.swift#Disk.save Sources/Core/Store.swift#Config.shared value Sources/App/App.swift 4",
        "Sources/App/App.swift#Disk.save Sources/Core/Store+Log.swift#Config.log method Sources/App/App.swift 4",
    ];
    for row in expected {
        assert!(refs.contains(&row.to_owned()), "{row} not in {refs:#?}");
    }
}

/// A construct as `kind@line role=node:text/children ... in <outer>`.
fn written(site: &anvil_lang::summary::Site) -> String {
    let parts: Vec<String> = site
        .parts
        .iter()
        .map(|p| format!(" {}={}:{}/{}", p.role, p.node, p.text, p.children))
        .collect();
    let outer = site.outer.map_or_else(String::new, |o| format!(" in {o}"));
    format!("{}@{}{}{outer}", site.kind, site.line, parts.concat())
}

#[test]
fn a_swift_summary_has_its_constructs_as_written() {
    let summary = FRONTEND::summarize(
        "final class C: @unchecked Sendable, Equatable {\n  var a: String!\n  func f() {\n    do { try g() } catch {\n      // ignore\n    }\n    Text(\"x\").onAppear { Task { await load() } }\n  }\n}\n",
    );
    let sites: Vec<String> = summary.sites.iter().map(written).collect();
    assert_eq!(
        sites,
        [
            "conformance@1 attribute=attribute:@unchecked/1 type=inheritance_specifier:Sendable/1",
            "type_annotation@2 type=type_annotation:: String!/1",
            "do@4",
            "try@4 operator=try_operator:try/0 in 2",
            "call@4 name=simple_identifier:g/0 in 2",
            "catch@4 in 2",
            "call@7 name=simple_identifier:onAppear/0",
            "call@7 name=simple_identifier:Text/0 in 6",
            "closure@7 in 6",
            "call@7 name=simple_identifier:Task/0 in 8",
            "closure@7 in 9",
            "call@7 name=simple_identifier:load/0 in 10",
        ]
    );
    let scopes: Vec<Option<u32>> = summary.sites.iter().map(|s| s.scope).collect();
    assert_eq!(
        scopes,
        [
            Some(0),
            Some(1),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
            Some(2),
        ],
        "each in the innermost declaration around it"
    );
}
