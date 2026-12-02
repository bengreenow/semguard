//! `semguard baseline`: the violations a project already had don't fail a check.

mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::{json, project, write};

fn semguard(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .env("SEMGUARD_HOME", home)
        .env("SEMGUARD_SERVER", "off")
        .output()
        .unwrap()
}

fn statuses(report: &serde_json::Value) -> Vec<(String, String)> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["rule"].as_str().unwrap().to_owned(),
                v["status"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_baseline_accepts_what_it_lists_and_says_what_is_gone() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = semguard(tmp.path(), home.path(), &["baseline"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "3 violations accepted in .semguard/baseline.json.\n"
    );
    let output = semguard(tmp.path(), home.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0));
    let report = json(&output);
    assert!(
        statuses(&report)
            .iter()
            .all(|(_, status)| status == "baselined")
    );

    // Breaking the cycle leaves two baselined violations gone.
    write(tmp.path(), "src/b.rs", "pub fn g() {}\n");
    let output = semguard(tmp.path(), home.path(), &["check"]);
    let human = String::from_utf8_lossy(&output.stdout);
    assert!(
        human.contains(
            "2 violations the baseline accepts are gone: `semguard baseline` drops them."
        ),
        "{human}"
    );
}
