//! TypeScript (RFD0004): a check over the fact database, kept up to date file by file,
//! answers what a check from nothing answers.

// The Rust project there isn't this test's.
#[allow(dead_code)]
mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::{json, write};

fn anvil(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .env("ANVIL_HOME", home)
        .env("ANVIL_SERVER", "off")
        .output()
        .unwrap()
}

/// A TypeScript project whose `ui` and `data` directories import each other.
fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"demo\" }\n");
    write(
        root,
        "src/ui/button.ts",
        "import { load } from '../data/load';\nexport function Button() { return load(); }\n",
    );
    write(
        root,
        "src/data/load.ts",
        "import { Button } from '../ui/button';\nexport function load() { return Button; }\n",
    );
    write(
        root,
        "src/main.ts",
        "import { Button } from './ui/button';\nimport { missing } from './nowhere';\nButton();\nmissing();\n",
    );
    write(
        root,
        ".anvil/rules/no-directory-cycles.dl",
        "% Directories must not depend on each other in a cycle.\nscc(Parent, Scc, _), scc_member(Scc, Dir), symbol(Dir, directory, _)\n",
    );
    write(
        root,
        ".anvil/rules/unresolved-imports.dl",
        "% Relative imports resolve.\nts:unresolved(File, Specifier)\n",
    );
    write(
        root,
        ".anvil/rules/no-calls-into-ui.dl",
        "% Only `ui` calls into `ui`.\nref(From, To, call, File, Line), within(To, \"src/ui\"), !within(From, \"src/ui\")\n",
    );
    tmp
}

/// The violations of a check, each as its rule and bindings, sorted.
fn violations(output: &Output) -> Vec<String> {
    let report = json(output);
    let mut found: Vec<String> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| format!("{} {}", v["rule"].as_str().unwrap(), v["bindings"]))
        .collect();
    found.sort();
    found
}

/// The project's violations from its fact database, and from nothing: they must agree.
fn checked(root: &Path, home: &Path) -> (Vec<String>, serde_json::Value) {
    let warm = anvil(root, home, &["check", "--format", "json"]);
    let cold = anvil(root, home, &["check", "--no-cache", "--format", "json"]);
    let found = violations(&warm);
    assert_eq!(
        found,
        violations(&cold),
        "the database answers what a check from nothing does"
    );
    (found, json(&warm))
}

fn rules(found: &[String]) -> Vec<&str> {
    let mut rules: Vec<&str> = found.iter().map(|v| v.split(' ').next().unwrap()).collect();
    rules.sort_unstable();
    rules
}

#[test]
fn the_database_follows_every_change() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let root = tmp.path();

    let (found, report) = checked(root, home.path());
    assert_eq!(
        rules(&found),
        // `load.ts` names `Button` but doesn't call it.
        [
            "no-calls-into-ui",
            "no-directory-cycles",
            "no-directory-cycles",
            "unresolved-imports"
        ],
        "{found:#?}"
    );
    // package.json is kept to see imports move, but isn't counted: as without the database.
    assert_eq!(report["files"]["computed"], 3, "three sources");
    assert_eq!(report["files"]["total"], 3);

    // Nothing changed: nothing is read again.
    let (_, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 0);

    // Breaking the cycle: one file extracted again.
    write(
        root,
        "src/data/load.ts",
        "export function load() { return 1; }\n",
    );
    let (found, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 1);
    assert!(
        !found.iter().any(|v| v.starts_with("no-directory-cycles")),
        "{found:#?}"
    );

    // The import that didn't resolve now does: `main.ts` is extracted again though it
    // didn't change.
    write(root, "src/nowhere.ts", "export function missing() {}\n");
    let (found, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 2, "the new file, and main.ts");
    assert_eq!(
        report["files"]["total"], 4,
        "main.ts counted once, as computed: {}",
        report["files"]
    );
    assert!(
        !found.iter().any(|v| v.starts_with("unresolved-imports")),
        "{found:#?}"
    );

    // A file removed is forgotten.
    std::fs::remove_file(root.join("src/ui/button.ts")).unwrap();
    let (found, _) = checked(root, home.path());
    assert!(
        !found.iter().any(|v| v.contains("src/ui/button.ts#")),
        "{found:#?}"
    );
}

#[test]
fn query_and_facts_read_the_database() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = anvil(
        tmp.path(),
        home.path(),
        &[
            "query",
            "--format",
            "json",
            "ts:import(\"src/main.ts\", Local, Target, _, _)",
        ],
    );
    let answers = json(&output);
    let mut targets: Vec<String> = answers
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["Target"].as_str().unwrap().to_owned())
        .collect();
    targets.sort();
    assert_eq!(targets, ["./nowhere", "src/ui/button.ts"]);

    let output = anvil(tmp.path(), home.path(), &["facts", "ts:export"]);
    let facts = String::from_utf8_lossy(&output.stdout);
    assert!(
        facts.contains("ts:export(\"src/data/load.ts\", \"load\", \"src/data/load.ts#load\")."),
        "{facts}"
    );
}

#[test]
fn syntax_facts_are_extracted_when_a_rule_reads_one() {
    let tmp = project();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    let (_, report) = checked(root, home.path());
    let facts = anvil(root, home.path(), &["facts"]);
    let facts = String::from_utf8_lossy(&facts.stdout);
    assert!(facts.contains("ts:import("), "{facts}");
    assert!(
        !facts.contains("ts:expr("),
        "none of a file's syntax: no rule reads it"
    );
    let files = report["files"]["computed"].as_u64().unwrap();

    write(
        root,
        ".anvil/rules/no-calls.dl",
        "% No calls.\nts:expr(_, _, call, Text, File, Line)\n",
    );
    let (found, report) = checked(root, home.path());
    let calls: Vec<&String> = found
        .iter()
        .filter(|v| v.starts_with("no-calls "))
        .collect();
    assert_eq!(calls.len(), 3, "Button(), load(), missing(): {found:?}");
    assert_eq!(
        report["files"]["computed"], files,
        "every file extracted again"
    );

    // A query that reads none of them is checked with what the rules want, kept.
    let query = anvil(root, home.path(), &["query", "ts:export(File, Name, _)"]);
    assert!(query.status.success());
    let report = json(&anvil(root, home.path(), &["check", "--format", "json"]));
    assert_eq!(report["files"]["computed"], 0, "and then not: {report}");

    std::fs::remove_file(root.join(".anvil/rules/no-calls.dl")).unwrap();
    let report = json(&anvil(root, home.path(), &["check", "--format", "json"]));
    assert_eq!(
        report["files"]["computed"], files,
        "nor kept when no rule reads them"
    );
    let facts = anvil(root, home.path(), &["facts"]);
    assert!(!String::from_utf8_lossy(&facts.stdout).contains("ts:expr("));
}
