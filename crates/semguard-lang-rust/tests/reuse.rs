//! Resolving only what changed (RFD0007): what a run replays from the last is exactly what
//! resolving everything again would find.

use std::fs;
use std::path::Path;

use semguard_cache::{FileCache, Home, Inputs, ProjectId};
use semguard_graph::{FactValue, core_facts};

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Three crates: `a` depends on `b`; `c` on neither.
fn workspace(root: &Path) {
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\n",
    );
    write(
        root,
        "a/Cargo.toml",
        "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../b\" }\n",
    );
    write(
        root,
        "a/src/lib.rs",
        "mod inner;\nuse b::util::Thing;\npub fn run() {\n    b::helper();\n    Thing.go();\n    missing::x();\n}\n",
    );
    write(
        root,
        "a/src/inner.rs",
        "pub fn f() {\n    super::run();\n}\n",
    );
    write(root, "b/Cargo.toml", "[package]\nname = \"b\"\n");
    write(
        root,
        "b/src/lib.rs",
        "pub mod util;\npub fn helper() -> u8 {\n    1\n}\n",
    );
    write(
        root,
        "b/src/util.rs",
        "pub struct Thing;\nimpl Thing {\n    pub fn go(&self) {}\n}\n",
    );
    write(root, "c/Cargo.toml", "[package]\nname = \"c\"\n");
    write(
        root,
        "c/src/lib.rs",
        "pub fn alone() {\n    std::mem::drop(1);\n}\n",
    );
}

/// Every fact of an analysis, each relation's rows sorted.
fn facts(analysis: &semguard_lang_rust::Analysis) -> Vec<String> {
    let mut all = core_facts(&analysis.graph).facts;
    all.extend(analysis.facts.clone());
    let mut rows: Vec<String> = all
        .into_relations()
        .flat_map(|(relation, rows)| {
            rows.into_iter().map(move |row| {
                let columns: Vec<String> = row
                    .iter()
                    .map(|value| match value {
                        FactValue::Str(s) => s.to_string(),
                        FactValue::Int(i) => i.to_string(),
                    })
                    .collect();
                format!("{relation}({})", columns.join(", "))
            })
        })
        .collect();
    rows.sort();
    rows
}

struct Runs {
    home: tempfile::TempDir,
}

impl Runs {
    /// Analyzes `root` with the cache, and checks it finds what analyzing it from nothing
    /// finds. How many files were replayed.
    fn analyze(&self, root: &Path) -> usize {
        let home = Home::at(self.home.path().to_path_buf());
        let extractor = semguard_cache::extractor_key(
            semguard_lang_rust::EXTRACTOR.0,
            semguard_lang_rust::EXTRACTOR.1,
        );
        let cache = FileCache::open(&home, &ProjectId::named("reuse"), root, &extractor);
        let wanted = semguard_lang_rust::Wanted::default();
        let cached =
            semguard_lang_rust::analyze(root, &cache, &|_| false, &Inputs::new(), &wanted).unwrap();
        cache.save();
        let fresh = semguard_lang_rust::analyze(
            root,
            &FileCache::disabled(),
            &|_| false,
            &Inputs::new(),
            &wanted,
        )
        .unwrap();
        assert_eq!(fresh.replayed, 0);
        let found = facts(&cached);
        assert!(
            found.iter().any(|row| row.starts_with("ref(")),
            "{found:#?}"
        );
        assert_eq!(found, facts(&fresh));
        cached.replayed
    }
}

#[test]
fn a_run_replays_what_didn_t_change_and_finds_what_resolving_everything_finds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    workspace(root);
    let runs = Runs {
        home: tempfile::tempdir().unwrap(),
    };
    // a/src/lib.rs, a/src/inner.rs, b/src/lib.rs, b/src/util.rs, c/src/lib.rs.
    let files = 5;
    assert_eq!(runs.analyze(root), 0);
    assert_eq!(runs.analyze(root), files);

    // A body changed: only its file is resolved again.
    write(
        root,
        "a/src/inner.rs",
        "pub fn f() {\n    super::run();\n    crate::run();\n}\n",
    );
    assert_eq!(runs.analyze(root), files - 1);

    // A line above what `b` declares moves it, but changes no other file's references.
    write(
        root,
        "b/src/util.rs",
        "\npub struct Thing;\nimpl Thing {\n    pub fn go(&self) {}\n}\n",
    );
    assert_eq!(runs.analyze(root), files - 1);

    // `b` declares a method: `b`, and `a`, which can reach it, are resolved again.
    write(
        root,
        "b/src/util.rs",
        "pub struct Thing;\nimpl Thing {\n    pub fn go(&self) {}\n    pub fn stop(&self) {}\n}\n",
    );
    assert_eq!(runs.analyze(root), 1);

    // `b` no longer declares what `a` calls: `a`'s path to it no longer resolves.
    write(root, "b/src/lib.rs", "pub mod util;\n");
    assert_eq!(runs.analyze(root), 1);
}

#[test]
fn what_is_wanted_leaves_out_other_relations_and_changes_none_it_keeps() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    workspace(root);
    // A function that only forwards to a path outside the project: resolving it names
    // an external symbol, wanted or not.
    write(
        root,
        "c/src/lib.rs",
        "pub fn alone() {\n    std::mem::drop(1);\n}\npub fn out() -> String {\n    std::env::args().collect()\n}\npub fn ahead(x: u8) -> u8 {\n    core::convert::identity(x)\n}\n",
    );
    let analyze = |wanted: &semguard_lang_rust::Wanted| {
        let cache = FileCache::disabled();
        semguard_lang_rust::analyze(root, &cache, &|_| false, &Inputs::new(), wanted).unwrap()
    };
    let all = analyze(&semguard_lang_rust::Wanted::all());
    let kept = ["rust:method_call", "rust:crate", "rust:test_only"];
    let some = analyze(&semguard_lang_rust::Wanted::only(|relation| {
        kept.contains(&relation)
    }));
    assert!(all.facts.get("rust:forwards").iter().any(
        |row| matches!(&row[1], FactValue::Str(to) if to.as_ref() == "core::convert::identity")
    ));
    assert_eq!(
        facts(&some)
            .iter()
            .filter(|row| row.starts_with("symbol("))
            .count(),
        facts(&all)
            .iter()
            .filter(|row| row.starts_with("symbol("))
            .count()
    );
    let of = |analysis: &semguard_lang_rust::Analysis, relation: &str| {
        facts(analysis)
            .into_iter()
            .filter(|row| row.starts_with(&format!("{relation}(")))
            .collect::<Vec<_>>()
    };
    for relation in ["symbol", "within", "ref", "rust:method_call", "rust:crate"] {
        assert_eq!(of(&some, relation), of(&all, relation), "{relation}");
    }
    for relation in [
        "rust:lines",
        "rust:visibility",
        "rust:forwards",
        "rust:params",
    ] {
        assert!(!of(&all, relation).is_empty(), "{relation}");
        assert!(of(&some, relation).is_empty(), "{relation}");
    }
}
