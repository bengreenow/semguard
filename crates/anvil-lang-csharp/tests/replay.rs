//! Replaying what the last check resolved (RFD0020) finds what resolving everything finds,
//! in C#, whose names are looked up in namespaces and their `using`s: after a body edit, a
//! line added above a declaration, a new method another file calls, a method removed while
//! a call still names it, and a `using` changed.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::resolve::{Replay, Resolutions};
use anvil_lang_csharp::CSharp;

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
        anvil_lang::load::<CSharp>(root, &FileCache::disabled(), &|_| false, &Inputs::new());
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
            0,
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
