//! `anvil check --base` and `anvil baseline`: a project's violations it already had don't
//! fail a check, and rules can ask about a base revision.

mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::{json, project, write};

fn anvil(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .env("ANVIL_HOME", home)
        .env("ANVIL_SERVER", "off")
        .output()
        .unwrap()
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// The test project, committed: its cycle between `a` and `b` is in `HEAD`.
fn committed() -> tempfile::TempDir {
    let tmp = project();
    let root = tmp.path();
    git(root, &["init", "-q"]);
    git(root, &["config", "user.email", "a@b.c"]);
    git(root, &["config", "user.name", "a"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "a cycle"]);
    tmp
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
fn what_the_base_has_too_does_not_fail_the_check() {
    let tmp = committed();
    let home = tempfile::tempdir().unwrap();
    let output = anvil(
        tmp.path(),
        home.path(),
        &["check", "--base", "HEAD", "--format", "json"],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = json(&output);
    assert_eq!(report["base"]["revision"], "HEAD");
    assert_eq!(report["counts"]["errors"], 0);
    assert_eq!(report["counts"]["existing"], 3);

    // A new cycle is new.
    write(
        tmp.path(),
        "src/lib.rs",
        "mod a;\nmod b;\nmod c;\nmod d;\nmod config;\n",
    );
    write(
        tmp.path(),
        "src/c.rs",
        "pub fn f() {\n    crate::d::g();\n}\n",
    );
    write(
        tmp.path(),
        "src/d.rs",
        "pub fn g() {\n    crate::c::f();\n}\n",
    );
    let output = anvil(
        tmp.path(),
        home.path(),
        &["check", "--base", "HEAD", "--format", "json"],
    );
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    let new: Vec<&str> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["status"] == "new")
        .map(|v| v["bindings"]["Module"].as_str().unwrap())
        .collect();
    assert_eq!(new, ["demo::c", "demo::d"]);

    let human = anvil(tmp.path(), home.path(), &["check", "--base", "HEAD"]);
    let human = String::from_utf8_lossy(&human.stdout);
    assert!(
        human.contains("2 new violations (2 errors, 0 warnings)"),
        "{human}"
    );
    assert!(
        human.contains("Not shown: 2 violations in HEAD ("),
        "{human}"
    );
}

#[test]
fn a_rule_can_ask_about_the_base_and_runs_only_against_one() {
    let tmp = committed();
    write(
        tmp.path(),
        ".anvil/rules/no-new-env.dl",
        "% No new readers of the environment.\nref(From, To, _, File, Line), startsWith(To, \"std::env::\"), !base:ref(From, To, _, _, _)\n",
    );
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["check", "--format", "json"]);
    let report = json(&output);
    assert_eq!(report["skipped"], serde_json::json!(["no-new-env"]));
    let human = anvil(tmp.path(), home.path(), &["check"]);
    assert!(String::from_utf8_lossy(&human.stdout).contains("Not run without --base: no-new-env."));

    write(
        tmp.path(),
        "src/a.rs",
        "pub fn f() {\n    crate::b::g();\n    let _ = std::env::var(\"NEW\");\n}\n",
    );
    let output = anvil(
        tmp.path(),
        home.path(),
        &["check", "--base", "HEAD", "--format", "json"],
    );
    let report = json(&output);
    let new_env: Vec<&str> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["rule"] == "no-new-env")
        .map(|v| v["bindings"]["From"].as_str().unwrap())
        .collect();
    assert_eq!(new_env, ["demo::a::f"]);
}

#[test]
fn a_baseline_accepts_what_it_lists_and_says_what_is_gone() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["baseline"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "3 violations accepted in .anvil/baseline.json.\n"
    );
    let output = anvil(tmp.path(), home.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0));
    let report = json(&output);
    assert!(
        statuses(&report)
            .iter()
            .all(|(_, status)| status == "baselined")
    );

    // Breaking the cycle leaves two baselined violations gone.
    write(tmp.path(), "src/b.rs", "pub fn g() {}\n");
    let output = anvil(tmp.path(), home.path(), &["check"]);
    let human = String::from_utf8_lossy(&output.stdout);
    assert!(
        human.contains("2 violations the baseline accepts are gone: `anvil baseline` drops them."),
        "{human}"
    );
}
