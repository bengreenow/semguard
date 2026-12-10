#![cfg(unix)]
//! `semguard check` through `semguard server` (RFD0002): the same answers as without it, never a
//! stale one.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use common::{json, project, write};
use serde_json::Value;

/// An semguard home whose server is stopped when the test ends, however it ends.
struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// `semguard` with `args`: `bin`, or the one built, asking the server.
    fn run(&self, bin: Option<&Path>, root: &Path, args: &[&str]) -> Output {
        let bin = bin.map_or_else(
            || PathBuf::from(env!("CARGO_BIN_EXE_semguard")),
            Path::to_path_buf,
        );
        Command::new(bin)
            .args(["--root", root.to_str().unwrap()])
            .args(args)
            .env("SEMGUARD_HOME", self.path())
            .env("SEMGUARD_SERVER", "on")
            .output()
            .unwrap()
    }

    fn semguard(&self, root: &Path, args: &[&str]) -> Output {
        self.run(None, root, args)
    }

    /// `semguard check --format json`, which the server answered.
    fn check(&self, root: &Path) -> Value {
        let output = self.semguard(root, &["check", "--format", "json"]);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "",
            "the server answered"
        );
        let report = json(&output);
        assert!(report["server"].is_object(), "{report}");
        report
    }

    fn status(&self) -> String {
        let output = self.semguard(self.path(), &["server", "status"]);
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.semguard(self.path(), &["server", "stop"]);
    }
}

/// Each violation's rule and what it binds.
fn violations(report: &Value) -> Vec<String> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|violation| format!("{} {}", violation["rule"], violation["bindings"]))
        .collect()
}

/// How many checks `server status` says the server made of its one project.
fn checks(status: &str) -> u64 {
    let words: Vec<&str> = status.split_whitespace().collect();
    words
        .windows(2)
        .find(|pair| pair[1].starts_with("checks"))
        .and_then(|pair| pair[0].parse().ok())
        .unwrap_or(0)
}

fn check_here(root: &Path, home: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", root.to_str().unwrap(), "check", "--no-server"])
        .args(["--format", "json"])
        .env("SEMGUARD_HOME", home)
        .output()
        .unwrap()
}

#[test]
fn the_server_answers_as_a_check_without_it_would() {
    let tmp = project();
    let home = Home::new();
    let here = check_here(tmp.path(), home.path());
    assert_eq!(json(&here)["server"], Value::Null);

    let output = home.semguard(tmp.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), here.status.code());
    assert!(output.stdout.ends_with(b"}\n"), "one JSON object, one line");
    let first = json(&output);
    assert_eq!(first["server"]["answer"], "checked");
    // Field by field, in the order a check without the server writes them, but for how
    // long it took and what it could reuse.
    let here = json(&here);
    let keys = |report: &Value| {
        report
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&first), keys(&here));
    for key in [
        "passed",
        "violations",
        "counts",
        "gone",
        "rules",
        "symbols",
        "facts",
    ] {
        assert_eq!(first[key], here[key], "{key}");
    }

    let second = home.check(tmp.path());
    assert_eq!(second["server"]["answer"], "reused");
    assert_eq!(second["violations"], first["violations"]);

    let human = home.semguard(tmp.path(), &["check"]);
    assert_eq!(
        String::from_utf8_lossy(&human.stderr),
        "",
        "the server answered"
    );
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(
        text.contains("\n3 violations (2 errors, 1 warning) from 2 rules, in "),
        "{text}"
    );

    // Each form is kept apart: JSON again, after the report was served to be rendered.
    let third = home.check(tmp.path());
    assert_eq!(third["server"]["answer"], "reused");
    assert_eq!(keys(&third), keys(&here));
    assert_eq!(third["violations"], first["violations"]);
}

#[test]
fn fresh_and_reused_warning_groups_include_every_new_location_but_not_the_baseline() {
    let tmp = project();
    let root = tmp.path();
    let home = Home::new();
    assert!(home.semguard(root, &["baseline"]).status.success());

    write(
        root,
        "semguard.toml",
        "[rules]\nwarn = [\"env-chokepoint\", \"frequent\", \"a\", \"b\", \"c\", \"d\", \"e\", \"f\"]\n",
    );
    for name in ["a", "b", "c", "d", "e", "f"] {
        write(
            root,
            &format!(".semguard/rules/{name}.dl"),
            "% One config call.\nref(From, \"std::env::var\", _, File, Line), within(From, \"demo::config\")\n",
        );
    }
    write(
        root,
        ".semguard/rules/frequent.dl",
        "% Any environment read.\nref(From, \"std::env::var\", _, File, Line)\n",
    );

    for _ in 0..2 {
        let output = home.semguard(root, &["check"]);
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        let (config, lib) = text.split_once("src/lib.rs\n").unwrap();
        assert!(config.starts_with("src/config.rs\n"), "{text}");
        assert_eq!(config.matches("src/config.rs").count(), 1);
        assert_eq!(config.matches("warning[").count(), 7, "{config}");
        for name in ["a", "b", "c", "d", "e", "f"] {
            assert!(
                config.contains(&format!("  warning[{name}]\n  One config call.\n\n    2\n")),
                "{config}"
            );
        }
        let rule = "  warning[frequent]\n  Any environment read.\n\n    ";
        assert!(config.contains(&format!("{rule}2\n")), "{config}");
        assert!(lib.starts_with(&format!("{rule}6\n")), "{lib}");
        assert_eq!(lib.matches("warning[").count(), 1, "{lib}");
        assert!(
            !text.contains("env-chokepoint") && !text.contains("error["),
            "{text}"
        );
        assert!(
            text.contains("0 errors, 8 warnings") && text.contains("3 baselined"),
            "{text}"
        );
    }
    assert!(
        home.status().contains("1 checks, 1 reused"),
        "{}",
        home.status()
    );
    let full = home.semguard(root, &["check", "--format", "full"]);
    let full = String::from_utf8(full.stdout).unwrap();
    assert_eq!(full.matches("warning[").count(), 8);
    assert!(!full.contains("warning[env-chokepoint]") && !full.contains("error["));
}

#[test]
fn a_change_is_seen_and_a_report_is_never_reused_stale() {
    let tmp = project();
    let root = tmp.path();
    let home = Home::new();
    let before = violations(&home.check(root));
    assert_eq!(before.len(), 3);

    // A new module, declared in a file that changed: both are inputs.
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    write(root, "src/lib.rs", &format!("mod extra;\n{lib}"));
    write(
        root,
        "src/extra.rs",
        "pub fn home() -> Option<String> {\n    std::env::var(\"HOME\").ok()\n}\n",
    );
    let after = violations(&home.check(root));
    assert_eq!(after.len(), 4, "{after:#?}");
    assert!(
        after.iter().any(|v| v.contains("demo::extra::home")),
        "{after:#?}"
    );

    write(root, "src/lib.rs", &lib);
    std::fs::remove_file(root.join("src/extra.rs")).unwrap();
    assert_eq!(violations(&home.check(root)), before);
}

#[test]
fn a_module_file_created_where_one_was_looked_for_is_seen() {
    let tmp = project();
    let root = tmp.path();
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    write(root, "src/lib.rs", &format!("mod later;\n{lib}"));
    let home = Home::new();
    assert_eq!(violations(&home.check(root)).len(), 3);

    write(
        root,
        "src/later.rs",
        "pub fn user() -> Option<String> {\n    std::env::var(\"USER\").ok()\n}\n",
    );
    let after = violations(&home.check(root));
    assert!(
        after.iter().any(|v| v.contains("demo::later::user")),
        "{after:#?}"
    );
}

/// The server watches each project it checked, and checks it again once a change
/// settles: the next check is answered with what that found.
#[test]
fn a_change_is_checked_before_the_next_check_asks() {
    let tmp = project();
    let root = tmp.path();
    let home = Home::new();
    assert_eq!(violations(&home.check(root)).len(), 3);
    write(
        root,
        "src/a.rs",
        "pub fn f() {\n    crate::b::g();\n}\n\npub fn user() -> Option<String> {\n    std::env::var(\"USER\").ok()\n}\n",
    );

    let deadline = Instant::now() + Duration::from_secs(20);
    while checks(&home.status()) < 2 {
        assert!(
            Instant::now() < deadline,
            "the change wasn't checked: {}",
            home.status()
        );
    }
    let report = home.check(root);
    assert_eq!(report["server"]["answer"], "reused", "{report}");
    let found = violations(&report);
    assert!(
        found.iter().any(|v| v.contains("demo::a::user")),
        "{found:#?}"
    );
}

#[test]
fn a_rule_added_is_seen() {
    let tmp = project();
    let root = tmp.path();
    let home = Home::new();
    assert_eq!(home.check(root)["rules"].as_array().unwrap().len(), 2);
    write(
        root,
        ".semguard/rules/no-dbg.dl",
        "% No dbg!.\nref(From, \"std::dbg\", macro, File, Line)\n",
    );
    assert_eq!(home.check(root)["rules"].as_array().unwrap().len(), 3);
}

/// The server keeps the project it opened, with its rules, between checks: a rule or the
/// configuration edited where it is still reaches the next answer.
#[test]
fn a_rule_or_the_configuration_edited_in_place_is_seen() {
    let tmp = project();
    let root = tmp.path();
    let home = Home::new();
    let chokepoint = |report: &Value| -> Vec<String> {
        report["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|violation| violation["rule"] == "env-chokepoint")
            .map(|violation| format!("{} {}", violation["severity"], violation["file"]))
            .collect()
    };
    assert_eq!(
        chokepoint(&home.check(root)),
        ["\"warning\" \"src/lib.rs\""]
    );

    write(
        root,
        ".semguard/rules/env-chokepoint.dl",
        "% Only `a` reads the environment.\nref(From, To, _, File, Line), startsWith(To, \"std::env::var\"), !within(From, \"demo::a\")\n",
    );
    assert_eq!(
        chokepoint(&home.check(root)),
        [
            "\"warning\" \"src/config.rs\"",
            "\"warning\" \"src/lib.rs\""
        ]
    );

    write(root, "semguard.toml", "[rules]\n");
    assert_eq!(
        chokepoint(&home.check(root)),
        ["\"error\" \"src/config.rs\"", "\"error\" \"src/lib.rs\""]
    );
}

#[test]
fn a_check_that_fails_fails_as_it_would_without_the_server_and_is_not_kept() {
    let tmp = project();
    let root = tmp.path();
    write(
        root,
        ".semguard/rules/typo.dl",
        "% Typo.\nrefs(A, B, _, _, _)\n",
    );
    let home = Home::new();
    let here = check_here(root, home.path());
    let served = home.semguard(root, &["check", "--format", "json"]);
    assert_eq!(served.status.code(), Some(2));
    assert_eq!(served.stdout, here.stdout);
    assert_eq!(
        String::from_utf8_lossy(&served.stderr),
        String::from_utf8_lossy(&here.stderr)
    );

    write(
        root,
        ".semguard/rules/typo.dl",
        "% Typo.\nref(A, B, _, _, _), A != A\n",
    );
    assert_eq!(home.check(root)["passed"], false);
}

#[test]
fn a_relative_root_fails_as_it_would_without_the_server() {
    let tmp = project();
    let root = tmp.path();
    write(root, "Cargo.toml", "[package\n");
    let home = Home::new();
    let check = |server: &str| {
        Command::new(env!("CARGO_BIN_EXE_semguard"))
            .args(["--root", ".", "check"])
            .current_dir(root)
            .env("SEMGUARD_HOME", home.path())
            .env("SEMGUARD_SERVER", server)
            .output()
            .unwrap()
    };
    let here = check("off");
    let served = check("on");
    assert_eq!(served.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&served.stderr);
    assert!(stderr.contains("Cargo.toml"), "{stderr}");
    assert_eq!(stderr, String::from_utf8_lossy(&here.stderr));
}

#[test]
fn a_server_of_another_build_is_replaced() {
    let tmp = project();
    let home = Home::new();
    // A copy is another build: another inode.
    let bins = tempfile::tempdir().unwrap();
    let copy = bins.path().join("semguard");
    std::fs::copy(env!("CARGO_BIN_EXE_semguard"), &copy).unwrap();

    let output = home.run(Some(&copy), tmp.path(), &["check", "--format", "json"]);
    assert_eq!(json(&output)["server"]["answer"], "checked");
    let old = home.status();

    let report = home.check(tmp.path());
    assert_eq!(report["server"]["answer"], "checked", "a new server checks");
    let new = home.status();
    let pid = |status: &str| status.split(", ").nth(1).unwrap().to_owned();
    assert_ne!(pid(&old), pid(&new), "{old}\n{new}");
}

#[test]
fn loose_scans_do_not_outlive_the_default_client() {
    let user = tempfile::tempdir().unwrap();
    let directory = user.path().join("loose");
    let root = directory.as_path();
    let home = Home::new();
    // A private SEMGUARD_HOME must not make a previous ~/.semguard cache a project.
    write(user.path(), ".semguard/server.log", "");
    write(root, "other-repo/.git/HEAD", "ref: refs/heads/main\n");
    write(root, "query.sql", "DELETE FROM payments;\n");
    let auto = || {
        let output = Command::new(env!("CARGO_BIN_EXE_semguard"))
            .current_dir(root)
            .args(["check", "--format", "json"])
            .env("HOME", user.path())
            .env("SEMGUARD_HOME", home.path())
            .env_remove("CI")
            .env_remove("SEMGUARD_SERVER")
            .output()
            .unwrap();
        json(&output)
    };
    let loose = auto();
    assert!(loose["server"].is_null(), "{loose}");
    assert!(
        loose["violations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["file"] == "query.sql"),
        "{loose}"
    );
    assert_eq!(home.status(), "No server is running.\n");
    write(root, ".git/HEAD", "ref: refs/heads/main\n");
    assert_eq!(auto()["server"]["answer"], "checked");
}

#[test]
fn editing_a_parent_gitignore_invalidates_a_subdirectory_check() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    let root = repo.join("windows");
    let home = Home::new();
    write(repo, ".git", "gitdir: elsewhere\n");
    write(
        repo,
        "windows/semguard.toml",
        "[rules]\npacks = [\"sql\"]\n",
    );
    for file in ["windows/query.sql", "windows/app/obj/generated.sql"] {
        write(repo, file, "DELETE FROM payments;\n");
    }
    let files = || {
        home.check(&root)["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["rule"] == "sql/no-delete-without-where")
            .map(|v| v["file"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    write(repo, ".gitignore", "windows/**/obj/\n");
    assert_eq!(files(), ["query.sql"]);
    write(repo, ".gitignore", "");
    assert_eq!(files(), ["app/obj/generated.sql", "query.sql"]);
}

#[test]
fn status_lists_the_projects_kept_and_stop_stops() {
    let tmp = project();
    let home = Home::new();
    assert_eq!(home.status(), "No server is running.\n");
    home.check(tmp.path());
    home.check(tmp.path());
    let status = home.status();
    assert!(status.contains(tmp.path().to_str().unwrap()), "{status}");
    assert!(status.contains("1 checks, 1 reused"), "{status}");

    let stopped = home.semguard(tmp.path(), &["server", "stop"]);
    assert!(
        String::from_utf8_lossy(&stopped.stdout).starts_with("Stopped the server (pid "),
        "{stopped:?}"
    );
    assert_eq!(home.status(), "No server is running.\n");
}

#[test]
fn changing_only_the_ignore_policy_invalidates_a_suppressed_daemon_result() {
    assert_ignore_policy_change_is_seen(PolicyCheckTiming::Immediately);
}

#[test]
fn a_watcher_refreshed_ignore_policy_can_be_reused_without_suppressing_the_finding() {
    assert_ignore_policy_change_is_seen(PolicyCheckTiming::AfterWatcher);
}

#[derive(Clone, Copy)]
enum PolicyCheckTiming {
    Immediately,
    AfterWatcher,
}

fn assert_ignore_policy_change_is_seen(timing: PolicyCheckTiming) {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let home = Home::new();
    write(root, "package.json", "{}");
    let source = "% Supply an order.\n% semguard-ignore: reason\nts:expr(E, _, call, sort, File, Line), !ts:argument(E, 0, _)\n";
    write(root, ".semguard/rules/order.dl", source);
    write(
        root,
        "a.ts",
        "// semguard-file: -order -- generated file\na.sort();\n",
    );
    assert_eq!(home.check(root)["counts"]["errors"], 0);
    assert_eq!(home.check(root)["server"]["answer"], "reused");

    write(
        root,
        ".semguard/rules/order.dl",
        &source.replace("ignore: reason", "ignore: never"),
    );
    if matches!(timing, PolicyCheckTiming::AfterWatcher) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while checks(&home.status()) < 2 {
            assert!(Instant::now() < deadline, "the policy edit wasn't checked");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let changed = home.check(root);
    assert_eq!(changed["counts"]["errors"], 1, "{changed}");
    // The watcher may have refreshed the report before this client asked.
    assert!(
        matches!(
            changed["server"]["answer"].as_str(),
            Some("checked" | "reused")
        ),
        "unexpected server answer: {changed}"
    );
    if matches!(timing, PolicyCheckTiming::AfterWatcher) {
        assert_eq!(changed["server"]["answer"], "reused", "{changed}");
    }
    assert!(
        changed["violations"][0]["note"]
            .as_str()
            .unwrap()
            .contains("cannot be ignored")
    );
    let reused = home.check(root);
    assert_eq!(reused["server"]["answer"], "reused");
    assert_eq!(reused["violations"], changed["violations"]);
    assert_eq!(
        json(&check_here(root, home.path()))["violations"],
        changed["violations"]
    );
}

#[test]
fn fresh_and_reused_diagnostics_locate_only_the_current_source() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let home = Home::new();
    write(root, "package.json", "{}");
    write(
        root,
        ".semguard/rules/order.dl",
        "% Supply an order.\nts:expr(E, _, call, sort, File, Line), !ts:argument(E, 0, _)",
    );
    write(root, "a.ts", "a.sort(); b.sort();\n");
    let human = || String::from_utf8(home.semguard(root, &["check"]).stdout).unwrap();
    for text in [human(), human()] {
        assert_eq!(text.matches("error[order]").count(), 2, "{text}");
        assert!(
            text.contains("a.ts:1:1-1:9  error[order]\n  a.sort()"),
            "{text}"
        );
        assert!(
            text.contains("a.ts:1:11-1:19  error[order]\n  b.sort()"),
            "{text}"
        );
    }
    let cached = home.check(root);
    assert_eq!(cached["server"]["answer"], "reused");
    write(root, "a.ts", "a.sort(compare);\n  other.sort();\n");
    let edited = home.check(root);
    assert_eq!(edited["counts"]["errors"], 1);
    let span = &edited["violations"][0]["span"];
    assert_eq!(span["start"], serde_json::json!({"line":2,"column":3}));
    assert_eq!(span["end"], serde_json::json!({"line":2,"column":15}));
    assert_eq!(span["snippet"], "other.sort()");
}

#[test]
fn a_typescript_file_changed_added_or_removed_is_seen() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"demo\" }\n");
    write(root, "src/a.ts", "export function a() { return 1; }\n");
    write(
        root,
        ".semguard/rules/no-console.dl",
        "% No console.\nref(From, \"console\", _, File, Line)\n",
    );
    let home = Home::new();
    assert_eq!(violations(&home.check(root)).len(), 0);
    let reused = home.check(root);
    assert_eq!(reused["server"]["answer"], "reused");

    write(
        root,
        "src/a.ts",
        "export function a() { console.log(1); }\n",
    );
    let changed = home.check(root);
    assert!(
        matches!(
            changed["server"]["answer"].as_str(),
            Some("checked" | "reused")
        ),
        "unexpected server answer: {changed}"
    );
    assert_eq!(violations(&changed).len(), 1, "a file changed");

    write(
        root,
        "src/lib/b.ts",
        "export function b() { console.log(2); }\n",
    );
    assert_eq!(violations(&home.check(root)).len(), 2, "a file added");

    std::fs::remove_file(root.join("src/a.ts")).unwrap();
    let after = violations(&home.check(root));
    assert_eq!(after.len(), 1, "a file removed: {after:#?}");
    assert!(after[0].contains("src/lib/b.ts#b"), "{after:#?}");
}

#[test]
fn an_empty_non_project_directory_is_not_watched_or_kept() {
    let real = project();
    let empty = tempfile::tempdir().unwrap();
    let home = Home::new();

    // Start the server on a real project, then invoke check in an empty non-project dir.
    home.check(real.path());
    let output = home.semguard(empty.path(), &["check", "--format", "json"]);
    assert!(output.status.success(), "{output:?}");

    let status = home.status();
    assert!(status.contains(real.path().to_str().unwrap()), "{status}");
    assert!(
        !status.contains(empty.path().to_str().unwrap()),
        "empty non-project directory must not be watched or kept: {status}"
    );
}
