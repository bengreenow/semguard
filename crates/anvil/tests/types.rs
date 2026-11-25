//! Type facts: a rule naming `rust:method_target` runs rust-analyzer, and tells apart calls
//! of methods with the same name. Here rust-analyzer is a script that serves an index
//! written for the project, and counts its runs.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{json, project, write};
use protobuf::Message;
use scip::types::{Document, Index, Occurrence, SymbolRole};

const LIB: &str = "\
pub struct Store;

impl Store {
    pub fn execute(&self) {}
}

pub struct Log;

impl Log {
    pub fn execute(&self) {}
}

pub fn run(store: &Store, log: &Log) {
    store.execute();
    log.execute();
}
";

/// A project where `run` calls two methods named `execute`, and a rule that only one of
/// them may be called outside `demo::store`.
fn typed() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    write(root, "src/lib.rs", LIB);
    write(
        root,
        ".anvil/rules/store.dl",
        "% Only `store` executes.\nrust:method_target(From, \"demo::Store::execute\", File, Line), !within(From, \"demo::store\")\n",
    );
    tmp
}

/// What `rust-analyzer scip` writes for [`LIB`].
fn index() -> Vec<u8> {
    let occurrence = |line: i32, column: i32, symbol: &str, definition: bool| {
        let mut occurrence = Occurrence::new();
        occurrence.range = vec![line - 1, column, column + 7];
        occurrence.symbol = format!("rust-analyzer cargo demo 0.1.0 {symbol}");
        if definition {
            occurrence.symbol_roles = SymbolRole::Definition as i32;
        }
        occurrence
    };
    let mut document = Document::new();
    "src/lib.rs".clone_into(&mut document.relative_path);
    document.occurrences = vec![
        occurrence(4, 11, "impl#[Store]execute().", true),
        occurrence(10, 11, "impl#[Log]execute().", true),
        occurrence(14, 10, "impl#[Store]execute().", false),
        occurrence(15, 8, "impl#[Log]execute().", false),
        // `again`'s, once the project has it.
        occurrence(19, 10, "impl#[Store]execute().", false),
    ];
    let mut index = Index::new();
    index.documents.push(document);
    index.write_to_bytes().unwrap()
}

/// A rust-analyzer that writes `index` where it's asked to (`scip ROOT --output PATH`),
/// writes `stderr` and exits with `status`, and counts its runs in `runs`.
struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    fn new(status: u8, stderr: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("index.scip"), index()).unwrap();
        let script = format!(
            "#!/bin/sh\necho run >> '{dir}/runs'\ncp '{dir}/index.scip' \"$4\"\necho '{stderr}' >&2\nexit {status}\n",
            dir = dir.path().display()
        );
        let path = dir.path().join("rust-analyzer");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("rust-analyzer")
    }

    fn runs(&self) -> usize {
        fs::read_to_string(self.dir.path().join("runs")).map_or(0, |runs| runs.lines().count())
    }
}

fn check(root: &Path, home: &Path, rust_analyzer: &Path) -> Output {
    check_with(root, home, rust_analyzer, &[])
}

fn check_with(root: &Path, home: &Path, rust_analyzer: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "check",
            "--format",
            "json",
        ])
        .args(args)
        .env("ANVIL_HOME", home)
        .env("ANVIL_SERVER", "off")
        .env("ANVIL_RUST_ANALYZER", rust_analyzer)
        .output()
        .unwrap()
}

fn lines(report: &serde_json::Value) -> Vec<u64> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|violation| violation["line"].as_u64().unwrap())
        .collect()
}

#[test]
fn a_method_call_is_told_apart_by_its_receiver_s_type() {
    let project = typed();
    let home = tempfile::tempdir().unwrap();
    let fake = Fake::new(0, "");
    let output = check(project.path(), home.path(), &fake.path());
    assert!(!output.status.success());
    assert_eq!(
        lines(&json(&output)),
        [14],
        "`store.execute()` breaks the rule, `log.execute()` doesn't"
    );
    assert_eq!(fake.runs(), 1);
}

#[test]
fn type_facts_are_kept_until_the_project_changes() {
    let project = typed();
    let home = tempfile::tempdir().unwrap();
    let fake = Fake::new(0, "");
    check(project.path(), home.path(), &fake.path());
    check(project.path(), home.path(), &fake.path());
    assert_eq!(fake.runs(), 1, "the second check kept the first's facts");
    write(
        project.path(),
        "src/lib.rs",
        &format!("{LIB}\npub fn more() {{}}\n"),
    );
    let output = check(project.path(), home.path(), &fake.path());
    assert_eq!(fake.runs(), 2, "a changed file runs rust-analyzer again");
    assert_eq!(lines(&json(&output)), [14]);
}

#[test]
fn editing_rules_or_anvil_toml_keeps_type_facts() {
    let project = typed();
    let home = tempfile::tempdir().unwrap();
    let fake = Fake::new(0, "");
    check(project.path(), home.path(), &fake.path());
    write(
        project.path(),
        ".anvil/rules/store.dl",
        "% Only `store` executes, still.\nrust:method_target(From, \"demo::Store::execute\", File, Line), !within(From, \"demo::store\")\n",
    );
    // Its id would move the project's cache: anything else.
    write(project.path(), "anvil.toml", "# The demo's rules.\n");
    let output = check(project.path(), home.path(), &fake.path());
    assert_eq!(fake.runs(), 1, "rust-analyzer doesn't read anvil's files");
    assert_eq!(lines(&json(&output)), [14]);
}

#[test]
fn without_rust_analyzer_a_rule_needing_types_is_an_error() {
    let project = typed();
    let home = tempfile::tempdir().unwrap();
    let output = check(
        project.path(),
        home.path(),
        Path::new("/nonexistent/rust-analyzer"),
    );
    assert_eq!(output.status.code(), Some(2), "an error, not a pass");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("type facts"), "{stderr}");

    let failing = Fake::new(1, "no Cargo.toml here");
    let output = check(project.path(), home.path(), &failing.path());
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no Cargo.toml here"), "{stderr}");
}

#[test]
fn rules_without_types_never_run_rust_analyzer() {
    let project = project();
    let home = tempfile::tempdir().unwrap();
    let fake = Fake::new(0, "");
    let output = check(project.path(), home.path(), &fake.path());
    json(&output);
    assert_eq!(fake.runs(), 0);
}

#[test]
#[ignore = "runs rust-analyzer: `cargo test --test types -- --ignored`"]
fn rust_analyzer_tells_them_apart_too() {
    let project = typed();
    let home = tempfile::tempdir().unwrap();
    let output = Command::new("rustup")
        .args(["which", "rust-analyzer"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "rustup component add rust-analyzer"
    );
    let rust_analyzer = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim());
    let output = check(project.path(), home.path(), &rust_analyzer);
    assert_eq!(lines(&json(&output)), [14]);
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn a_ratchet_on_types_runs_rust_analyzer_only_with_a_base() {
    let project = typed();
    let root = project.path();
    fs::remove_file(root.join(".anvil/rules/store.dl")).unwrap();
    write(
        root,
        ".anvil/rules/no-new-executes.dl",
        "% No new callers of `Store::execute`.\nrust:method_target(From, \"demo::Store::execute\", File, Line),\n!base:rust:method_target(From, \"demo::Store::execute\", _, _)\n",
    );
    git(root, &["init", "-q"]);
    git(root, &["config", "user.email", "a@b.c"]);
    git(root, &["config", "user.name", "a"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "run executes"]);
    write(
        root,
        "src/lib.rs",
        &format!("{LIB}\npub fn again(store: &Store) {{\n    store.execute();\n}}\n"),
    );
    let home = tempfile::tempdir().unwrap();
    let fake = Fake::new(0, "");

    let report = json(&check(root, home.path(), &fake.path()));
    assert_eq!(report["skipped"], serde_json::json!(["no-new-executes"]));
    assert_eq!(fake.runs(), 0, "no rule that runs reads type facts");

    let output = check_with(root, home.path(), &fake.path(), &["--base", "HEAD"]);
    assert_eq!(lines(&json(&output)), [19], "`again` is new, `run` isn't");
    assert_eq!(fake.runs(), 2, "the project's tree and the base's");
}
