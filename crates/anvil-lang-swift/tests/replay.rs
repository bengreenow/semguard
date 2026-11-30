//! Replaying what the last check resolved (RFD0020) finds what resolving everything finds,
//! in Swift, whose files see their whole module and what they import: after a body edit, a
//! line added above a declaration, a new function another file calls, a function removed
//! while a call still names it, and an import changed.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::resolve::{Replay, Resolutions};
use anvil_lang_swift::Swift;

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
        anvil_lang::load::<Swift>(root, &FileCache::disabled(), &|_| false, &Inputs::new());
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

    let edits: [(&str, &str, &str, usize); 5] = [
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
            0,
        ),
        (
            "a function removed while a call names it",
            "Sources/App/Log.swift",
            "// Logs.\nfunc flush() {}\n",
            0,
        ),
        (
            "an import changed",
            "Sources/App/main.swift",
            "import Dispatch\n\nlet user = User()\nuser.save()\nlet url = URL(string: \"x\")\n",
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
