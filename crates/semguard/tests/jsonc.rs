//! Project-specific rules see Wrangler's JSONC as JSON syntax, not raw text.
#[allow(dead_code)]
mod common;

use std::process::Command;

#[test]
fn wrangler_requires_explicit_false_for_both_preview_settings() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = project.path();
    common::write(root, "semguard.toml", "[project]\nlanguages = [\"json\"]\n");
    common::write(
        root,
        ".semguard/rules/preview-endpoints.dl",
        include_str!("fixtures/preview-endpoints.dl"),
    );
    let check = |source: &str| {
        common::write(root, "wrangler.jsonc", source);
        let out = Command::new(env!("CARGO_BIN_EXE_semguard"))
            .current_dir(root)
            .env("SEMGUARD_HOME", home.path())
            .env("SEMGUARD_SERVER", "off")
            .args(["check", "--format", "json"])
            .output()
            .unwrap();
        assert!(matches!(out.status.code(), Some(0 | 1)), "{out:?}");
        let report = common::json(&out);
        let mut keys: Vec<_> = report["violations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                assert_eq!(v["file"], "wrangler.jsonc");
                v["bindings"]["Key"].as_str().unwrap().to_owned()
            })
            .collect();
        keys.sort();
        keys
    };
    assert_eq!(
        check(
            r#"{
      // "preview_urls": false is just a comment
      "workers_dev": true,
      "env": { "test": { "preview_urls": false } },
    }"#
        ),
        ["preview_urls", "workers_dev"]
    );
    assert_eq!(
        check(
            r#"{
      /* Keep both ephemeral endpoints off. */
      "workers_dev": false,
      "preview_urls": false,
    }"#
        ),
        Vec::<String>::new()
    );
}
