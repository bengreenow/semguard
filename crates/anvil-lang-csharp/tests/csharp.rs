//! C# summaries, resolution, and a file's facts against the project's.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::summary::DeclKind;
use anvil_lang::{Frontend, Project};
use anvil_lang_csharp::CSharp as FRONTEND;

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
fn a_csharp_summary_has_its_declarations_names_and_patterns() {
    let summary = FRONTEND::summarize(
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
    assert_eq!(summary.sites.len(), 0);
    assert_eq!(summary.imports.len(), 2);
    assert!(summary.imports[1].is_static);
    assert_eq!(summary.comments[0].text, "TODO: retry");
}

#[test]
fn a_files_facts_name_its_symbols_as_the_projects_do() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "src/X/X.csproj", "<Project />\n");
    write(
        root,
        "src/X/Y.cs",
        "namespace X;\nclass Y { void M() {} void M(int a) {} class Z {} }\n",
    );
    let symbols = files_facts_are_the_projects(&load(root));
    assert!(
        symbols.contains(&"src/X/Y.cs#Y.Z class Z".to_owned()),
        "{symbols:?}"
    );
}

#[test]
fn names_resolve_through_namespaces_and_usings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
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
    let refs = refs(&load(root));
    let expected = [
        "src/Lib/Use.cs#Use.M src/Lib/Json.cs#Json.Write call src/Lib/Use.cs 3",
        "src/Lib/Use.cs#Use.M System.Console.WriteLine call src/Lib/Use.cs 3",
    ];
    for row in expected {
        assert!(refs.contains(&row.to_owned()), "{row} not in {refs:#?}");
    }
}

#[test]
fn a_csharp_file_emits_full_ast_facts() {
    let source = r"#nullable disable
#pragma warning disable CS0168
#region X
class A {
  async void M(dynamic d, List<dynamic> l) {
    var x = y!;
    if (x == null) {}
    lock (this) { goto end; }
    try { } catch (Exception e) when (e != null) { throw e; } catch { }
    var r = F().Result;
#if false
#endif
  }
}
#endregion
";
    let summary = FRONTEND::summarize(source);
    assert_eq!(summary.sites.len(), 0);
    let facts = anvil_lang::file_facts::<FRONTEND>("A.cs", source);
    assert_ne!(facts.get("cs:node").len(), 0);
    assert_ne!(facts.get("cs:parent").len(), 0);
    assert_ne!(facts.get("cs:text").len(), 0);
    assert_ne!(facts.get("cs:decl_node").len(), 0);
}
