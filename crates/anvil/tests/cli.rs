//! `anvil` on a small project that breaks its rules.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(root, "anvil.toml", "[rules]\nwarn = [\"env-chokepoint\"]\n");
    write(
        root,
        "src/lib.rs",
        "mod a;\nmod b;\nmod config;\n\npub fn port() -> String {\n    std::env::var(\"PORT\").unwrap_or_default()\n}\n",
    );
    write(root, "src/a.rs", "pub fn f() {\n    crate::b::g();\n}\n");
    write(root, "src/b.rs", "pub fn g() {\n    crate::a::f();\n}\n");
    write(
        root,
        "src/config.rs",
        "pub fn load() -> Option<String> {\n    std::env::var(\"X\").ok()\n}\n",
    );
    write(
        root,
        ".anvil/rules/no-module-cycles.dl",
        "% Modules must not depend on each other in a cycle.\nscc(Parent, Scc, _), scc_member(Scc, Module), symbol(Module, module, _), defined_at(Module, File, Line)\n",
    );
    write(
        root,
        ".anvil/rules/env-chokepoint.dl",
        "% Only `config` reads the environment.\nref(From, To, _, File, Line), startsWith(To, \"std::env::var\"), !within(From, \"demo::config\")\n",
    );
    tmp
}

fn anvil(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .env("ANVIL_HOME", home)
        .output()
        .unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|err| {
        panic!(
            "{err}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn a_cycle_fails_the_check_and_a_warning_does_not() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    assert_eq!(report["passed"], false);
    assert_eq!(report["counts"]["errors"], 2);
    assert_eq!(report["counts"]["warnings"], 1);
    let violations = report["violations"].as_array().unwrap();
    let modules: Vec<&str> = violations
        .iter()
        .filter(|v| v["rule"] == "no-module-cycles")
        .map(|v| v["bindings"]["Module"].as_str().unwrap())
        .collect();
    assert_eq!(modules, ["demo::a", "demo::b"]);
    let env = violations
        .iter()
        .find(|v| v["rule"] == "env-chokepoint")
        .unwrap();
    assert_eq!(env["severity"], "warning");
    assert_eq!(env["file"], "src/lib.rs");
    assert_eq!(env["line"], 6);
    assert_eq!(env["bindings"]["From"], "demo::port");
    let names: Vec<&String> = env["bindings"].as_object().unwrap().keys().collect();
    assert_eq!(names, ["From", "To", "File", "Line"], "in the rule's order");
    let rules: Vec<&str> = report["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| rule["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        rules,
        [
            ".anvil/rules/env-chokepoint.dl",
            ".anvil/rules/no-module-cycles.dl"
        ]
    );
}

#[test]
fn a_second_check_reuses_every_file() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let first = json(&anvil(
        tmp.path(),
        home.path(),
        &["check", "--format", "json"],
    ));
    assert_eq!(first["files"]["computed"], 4);
    let second = json(&anvil(
        tmp.path(),
        home.path(),
        &["check", "--format", "json"],
    ));
    assert_eq!(second["files"]["computed"], 0);
    assert_eq!(second["files"]["total"], 4);
    assert_eq!(second["violations"], first["violations"]);
}

#[test]
fn the_human_report_reads_like_a_compiler() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["check"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("error[no-module-cycles]: Modules must not depend on each other in a cycle.\n  --> src/a.rs:1\n"), "{text}");
    assert!(text.contains("warning[env-chokepoint]: Only `config` reads the environment.\n  --> src/lib.rs:6\n   = From: demo::port, To: std::env::var\n"), "{text}");
    assert!(
        text.contains("\n3 violations (2 errors, 1 warning) from 2 rules, in "),
        "{text}"
    );
}

#[test]
fn a_broken_rule_is_an_error_that_says_where() {
    let tmp = project();
    write(
        tmp.path(),
        ".anvil/rules/typo.dl",
        "% Typo.\nrefs(A, B, _, _, _)\n",
    );
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["check"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains(".anvil/rules/typo.dl: there is no relation `refs` (did you mean `ref`?)"),
        "{stderr}"
    );
}

#[test]
fn a_query_answers_with_bindings() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = anvil(
        tmp.path(),
        home.path(),
        &[
            "query",
            "--format",
            "json",
            "dep(\"demo\", A, B), symbol(A, module, _)",
        ],
    );
    assert!(output.status.success());
    let answers = json(&output);
    assert_eq!(
        answers,
        serde_json::json!([{"A": "demo::a", "B": "demo::b"}, {"A": "demo::b", "B": "demo::a"}])
    );
}
