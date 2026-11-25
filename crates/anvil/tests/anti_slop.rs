//! anti-slop's rules, ported to Datalog over the TypeScript syntax facts
//! (`examples/anti-slop`), find what anti-slop's own tests expect: each of its cases is a
//! file of its own, checked with the rule it tests, which should find as many violations
//! in it as anti-slop does.

// The Rust project there isn't this test's.
#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{json, write};
use serde_json::Value;

/// A case of anti-slop's tests, as `parity/capture.mjs` reads it.
struct Case {
    rule: String,
    code: String,
    errors: usize,
    file: String,
    options: Option<Value>,
}

impl Case {
    fn parse(line: &str) -> Self {
        let case: Value = serde_json::from_str(line).unwrap();
        let text = |key: &str| case[key].as_str().map(str::to_owned);
        let file = text("filename").unwrap_or_else(|| match text("lang").as_deref() {
            Some("tsx") => "input.tsx".to_owned(),
            _ => "input.ts".to_owned(),
        });
        Self {
            rule: text("rule").unwrap(),
            code: text("code").unwrap(),
            errors: usize::try_from(case["errors"].as_u64().unwrap()).unwrap(),
            file,
            options: case["options"].get(0).cloned(),
        }
    }

    /// The rule file of the pack the case is checked with: the rule's, or the variant for
    /// its options. None for the vendored padding rule's own cases, which configure it
    /// otherwise.
    fn rule_file(&self) -> Option<String> {
        let rule = self.rule.trim_end_matches(" (custom markers)");
        if rule == "vendored padding removal" {
            return None;
        }
        let option = self.options.as_ref();
        if option.and_then(|o| o["allowInTypeGuards"].as_bool()) == Some(true) {
            return Some(format!("variants/{rule}+allowInTypeGuards.dl"));
        }
        if let Some(markers) = option.and_then(|o| o["markers"].as_array()) {
            let letters: String = markers
                .iter()
                .filter_map(Value::as_str)
                .flat_map(str::chars)
                .filter(char::is_ascii_alphabetic)
                .collect();
            return Some(format!("variants/{rule}+{letters}.dl"));
        }
        let effect = Path::new(PACK)
            .join("effect/rules")
            .join(format!("{rule}.dl"));
        Some(if effect.exists() {
            format!("effect/rules/{rule}.dl")
        } else {
            format!("rules/{rule}.dl")
        })
    }
}

const PACK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/anti-slop");

/// The cases of each rule file.
fn cases() -> BTreeMap<String, Vec<Case>> {
    let text = std::fs::read_to_string(Path::new(PACK).join("parity/cases.jsonl")).unwrap();
    let mut by_rule: BTreeMap<String, Vec<Case>> = BTreeMap::new();
    for case in text.lines().map(Case::parse) {
        if let Some(file) = case.rule_file() {
            by_rule.entry(file).or_default().push(case);
        }
    }
    by_rule
}

/// A project with the pack's library, `rule`, and each case as `caseN/<its file>`.
fn project(rule: &str, cases: &[Case]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{}\n");
    let library = std::fs::read_to_string(Path::new(PACK).join("lib/ts.dl")).unwrap();
    write(root, ".anvil/lib/ts.dl", &library);
    let source = std::fs::read_to_string(Path::new(PACK).join(rule)).unwrap();
    let name = Path::new(rule).file_name().unwrap().to_str().unwrap();
    write(root, &format!(".anvil/rules/{name}"), &source);
    for (at, case) in cases.iter().enumerate() {
        write(root, &format!("case{at}/{}", case.file), &case.code);
    }
    tmp
}

/// How many violations a check of `root` finds in each case's directory.
fn found(root: &Path, home: &Path, cases: usize) -> Vec<usize> {
    let output = Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap()])
        .args(["check", "--format", "json"])
        .env("ANVIL_HOME", home)
        .env("ANVIL_SERVER", "off")
        .output()
        .unwrap();
    let report = json(&output);
    let violations = report["violations"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"));
    (0..cases)
        .map(|at| {
            let dir = format!("case{at}/");
            violations
                .iter()
                .filter(|v| v["bindings"]["File"].as_str().unwrap().starts_with(&dir))
                .count()
        })
        .collect()
}

#[test]
fn the_ported_rules_find_what_anti_slop_does() {
    let home = tempfile::tempdir().unwrap();
    let mut disagree = Vec::new();
    let mut checked = 0;
    for (rule, cases) in cases() {
        let tmp = project(&rule, &cases);
        let found = found(tmp.path(), home.path(), cases.len());
        for (case, found) in cases.iter().zip(found) {
            checked += 1;
            if found != case.errors {
                let expected = case.errors;
                let code = case.code.replace('\n', "\n  ");
                disagree.push(format!(
                    "{rule}: expected {expected}, found {found}\n  {code}"
                ));
            }
        }
    }
    let rules: Vec<PathBuf> = ["rules", "effect/rules"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(Path::new(PACK).join(dir)).unwrap())
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(rules.len(), 23, "anti-slop's 18 rules and 5 of Effect's");
    assert_eq!(checked, 424, "every case but the vendored rule's own");
    assert!(disagree.is_empty(), "{}", disagree.join("\n\n"));
}
