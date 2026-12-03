//! The rule packs semguard ships (`packs/`, RFD0010) find what their fixtures expect.
//!
//! Each pack's `fixture/` is a small project that breaks each of its rules and keeps each
//! the ways the rule leaves alone; `expected.txt` is every place a check of it finds, a
//! `rule file:line` a line. A pack checked another way (anti-slop, against anti-slop's own
//! cases) has a `parity/` instead. `SEMGUARD_BLESS=1` writes what a check finds as expected.

#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::json;

const PACKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs");

fn packs() -> Vec<PathBuf> {
    let mut packs: Vec<PathBuf> = std::fs::read_dir(PACKS)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    packs.sort();
    packs
}

fn name(pack: &Path) -> &str {
    pack.file_name().unwrap().to_str().unwrap()
}

/// Copies `from` into `to`, directory by directory.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// Every place a check of the pack's fixture finds, as `rule file:line`, sorted.
fn found(pack: &Path) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    copy(&pack.join("fixture"), &root);
    let output = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", root.to_str().unwrap(), "--no-cache"])
        .args(["check", "--format", "json"])
        .env("SEMGUARD_HOME", tmp.path().join("home"))
        .env("SEMGUARD_SERVER", "off")
        .output()
        .unwrap();
    let report = json(&output);
    let violations = report["violations"]
        .as_array()
        .unwrap_or_else(|| panic!("{}: {report}", name(pack)));
    let mut found: Vec<String> = violations
        .iter()
        .map(|v| {
            format!(
                "{} {}:{}",
                v["rule"].as_str().unwrap(),
                v["file"].as_str().unwrap(),
                v["line"]
            )
        })
        .collect();
    found.sort();
    found
}

fn rules(pack: &Path) -> BTreeSet<String> {
    std::fs::read_dir(pack.join("rules"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "dl"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect()
}

#[test]
fn every_pack_finds_what_its_fixture_expects() {
    let bless = std::env::var_os("SEMGUARD_BLESS").is_some();
    let mut wrong = Vec::new();
    for pack in packs() {
        if pack.join("parity").is_dir() {
            continue;
        }
        assert!(
            pack.join("fixture").is_dir(),
            "{} has neither a fixture nor a parity test",
            name(&pack)
        );
        let found = found(&pack);
        let expected_path = pack.join("expected.txt");
        if bless {
            std::fs::write(&expected_path, found.join("\n") + "\n").unwrap();
            continue;
        }
        let expected: Vec<String> = std::fs::read_to_string(&expected_path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        if found != expected {
            let missing: Vec<&String> = expected.iter().filter(|e| !found.contains(e)).collect();
            let extra: Vec<&String> = found.iter().filter(|f| !expected.contains(f)).collect();
            wrong.push(format!(
                "{}:\n  expected, not found: {missing:?}\n  found, not expected: {extra:?}",
                name(&pack)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_rule_of_a_pack_fires_in_its_fixture() {
    let mut untested = Vec::new();
    for pack in packs() {
        let Ok(expected) = std::fs::read_to_string(pack.join("expected.txt")) else {
            continue;
        };
        let fired: BTreeSet<&str> = expected
            .lines()
            .filter_map(|line| line.split_once(' ')?.0.split_once('/'))
            .map(|(_, rule)| rule)
            .collect();
        let silent: Vec<String> = rules(&pack)
            .into_iter()
            .filter(|rule| !fired.contains(rule.as_str()))
            .collect();
        if !silent.is_empty() {
            untested.push(format!("{}: no fixture breaks {silent:?}", name(&pack)));
        }
    }
    assert!(untested.is_empty(), "{}", untested.join("\n"));
}

#[test]
fn semguard_rules_lists_a_packs_rules_with_their_severities() {
    let tmp = tempfile::tempdir().unwrap();
    common::write(tmp.path(), "Cargo.toml", "[package]\nname = \"demo\"\n");
    common::write(tmp.path(), "src/lib.rs", "");
    common::write(
        tmp.path(),
        "semguard.toml",
        "[rules]\npacks = [\"rust\"]\ndeny = [\"rust/no-unwrap\"]\noff = [\"rust/no-dbg\"]\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", tmp.path().to_str().unwrap(), "rules"])
        .output()
        .unwrap();
    let listed = String::from_utf8(output.stdout).unwrap();
    let severity = |rule: &str| {
        listed
            .lines()
            .find(|line| line.split_whitespace().nth(1) == Some(rule))
            .and_then(|line| line.split_whitespace().next())
            .map(str::to_owned)
    };
    assert_eq!(
        severity("rust/no-unwrap").as_deref(),
        Some("error"),
        "{listed}"
    );
    assert_eq!(severity("rust/no-dbg").as_deref(), Some("off"), "{listed}");
    assert_eq!(
        severity("rust/no-static-mut").as_deref(),
        Some("error"),
        "{listed}"
    );
    assert_eq!(
        severity("rust/function-size").as_deref(),
        Some("warning"),
        "{listed}"
    );
    assert_eq!(
        severity("rust/no-default-base").as_deref(),
        Some("off"),
        "{listed}"
    );
}

#[test]
fn naming_a_pack_semguard_doesnt_ship_fails_with_the_ones_it_does() {
    let tmp = tempfile::tempdir().unwrap();
    common::write(tmp.path(), "Cargo.toml", "[package]\nname = \"demo\"\n");
    common::write(tmp.path(), "semguard.toml", "[rules]\npacks = [\"rsut\"]\n");
    let output = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", tmp.path().to_str().unwrap(), "rules"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("no pack `rsut`"), "{stderr}");
    assert!(stderr.contains("rust"), "{stderr}");
}

#[test]
fn naming_a_rule_a_pack_doesnt_have_fails() {
    let tmp = tempfile::tempdir().unwrap();
    common::write(tmp.path(), "Cargo.toml", "[package]\nname = \"demo\"\n");
    common::write(
        tmp.path(),
        "semguard.toml",
        "[rules]\npacks = [\"rust\"]\nwarn = [\"rust/no-unwarp\"]\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", tmp.path().to_str().unwrap(), "rules"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("`rust/no-unwarp`"), "{stderr}");
}

#[test]
fn a_relation_a_pack_expects_is_the_projects_to_write() {
    let tmp = tempfile::tempdir().unwrap();
    common::write(tmp.path(), "Cargo.toml", "[package]\nname = \"demo\"\n");
    common::write(tmp.path(), "src/lib.rs", "pub fn f() {}\n");
    common::write(
        tmp.path(),
        "semguard.toml",
        "[rules]\npacks = [\"structure\"]\n",
    );
    let check = || {
        Command::new(env!("CARGO_BIN_EXE_semguard"))
            .args([
                "--root",
                tmp.path().to_str().unwrap(),
                "check",
                "--no-cache",
            ])
            .output()
            .unwrap()
    };
    // No layers written: `layer-order` has nothing to find, and nothing fails to load.
    let output = check();
    assert!(output.status.success(), "{output:?}");
    // Written with the wrong arity: the project's library says so.
    common::write(
        tmp.path(),
        ".semguard/lib/layers.dl",
        "structure_layer(\"demo\").\n",
    );
    let output = check();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("defines `structure_layer` with 1 arguments, but a pack reads it with 2"),
        "{stderr}"
    );
}
