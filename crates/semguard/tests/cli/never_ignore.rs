use super::{json, semguard, write};

#[test]
fn a_local_copy_can_forbid_comments_without_changing_the_pack_rule() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = project.path();
    write(root, "package.json", "{}");
    write(
        root,
        "semguard.toml",
        "[rules]\npacks = [\"typescript\"]\noff = [\"typescript/sort-has-comparator\"]\n",
    );
    let pack = semguard_check::packs::find("typescript").unwrap();
    let (_, source) = pack
        .rules
        .iter()
        .find(|(name, _)| *name == "sort-has-comparator")
        .unwrap();
    write(
        root,
        ".semguard/rules/ordered-sort.dl",
        &format!("% semguard-ignore: never\n{source}"),
    );

    for comment in [
        "// semguard: -ordered-sort",
        "// semguard: -ordered-sort -- justified here",
        "// semguard-file: -ordered-sort",
        "// semguard-file: -ordered-sort -- generated file",
        "// semguard-file: -ordered-sort\n// semguard: -ordered-sort -- another reason",
    ] {
        write(
            root,
            "cards.ts",
            &format!("const values = [2, 1];\n{comment}\nvalues.sort();\n"),
        );
        let checked = semguard(root, home.path(), &["check", "--format", "json"]);
        assert_eq!(checked.status.code(), Some(1), "{checked:?}");
        let report = json(&checked);
        let violations = report["violations"].as_array().unwrap();
        assert_eq!(violations.len(), 1, "{report}");
        assert_eq!(violations[0]["rule"], "ordered-sort");
        assert!(
            violations[0]["note"]
                .as_str()
                .unwrap()
                .contains("cannot be ignored")
        );
        let plain = semguard(root, home.path(), &["check"]);
        assert_eq!(plain.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&plain.stdout).contains("cannot be ignored"));
    }

    // "Never" concerns comments, not a project owner's explicit baseline.
    let accepted = semguard(root, home.path(), &["baseline"]);
    assert!(accepted.status.success(), "{accepted:?}");
    let accepted = semguard(root, home.path(), &["check", "--format", "json"]);
    assert_eq!(accepted.status.code(), Some(0));
    assert_eq!(json(&accepted)["violations"][0]["status"], "baselined");

    // Turn the local copy off and run the original: its existing opt-out still works.
    write(
        root,
        "semguard.toml",
        "[rules]\npacks = [\"typescript\"]\noff = [\"ordered-sort\"]\n",
    );
    write(
        root,
        "cards.ts",
        "const values = [2, 1];\n// semguard: -typescript/sort-has-comparator\nvalues.sort();\n",
    );
    let original = semguard(root, home.path(), &["check", "--format", "json"]);
    assert_eq!(original.status.code(), Some(0));
    assert_eq!(json(&original)["violations"], serde_json::json!([]));
}
