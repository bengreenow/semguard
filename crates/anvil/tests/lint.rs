//! oxlint's findings (`ts:lint`, RFD0004): found when a rule reads them, with the oxlint
//! rules the project's rules name and those its `.oxlintrc.json` turns on, kept per file in
//! the fact database, and the same without it.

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

/// Each violation's rule, file, line and oxlint rule, sorted.
fn findings(output: &Output) -> Vec<String> {
    let report = json(output);
    let mut found: Vec<String> = report["violations"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .map(|v| {
            let b = &v["bindings"];
            format!(
                "{} {}:{} {}",
                v["rule"].as_str().unwrap(),
                b["File"].as_str().unwrap_or("?"),
                b["Line"],
                b["Rule"].as_str().unwrap_or("-"),
            )
        })
        .collect();
    found.sort();
    found
}

/// The project's findings through its fact database, which must be what a check without
/// one finds, and the database check's report.
fn checked(root: &Path, home: &Path) -> (Vec<String>, serde_json::Value) {
    let warm = anvil(root, home, &["check", "--format", "json"]);
    let cold = anvil(root, home, &["check", "--no-cache", "--format", "json"]);
    let found = findings(&warm);
    assert_eq!(
        found,
        findings(&cold),
        "the database finds what memory does"
    );
    (found, json(&warm))
}

fn project(rules: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"demo\" }\n");
    for (name, source) in rules {
        write(root, &format!(".anvil/rules/{name}.dl"), source);
    }
    tmp
}

#[test]
fn a_rule_names_the_oxlint_rule_it_reads() {
    let tmp = project(&[(
        "no-any",
        "% No `any`.\nts:lint(File, Line, \"typescript/no-explicit-any\")\n",
    )]);
    let root = tmp.path();
    write(
        root,
        "src/a.ts",
        "export function f(x: any) {\n  return x;\n}\n",
    );
    write(
        root,
        "src/b.ts",
        "// eslint-disable-next-line typescript/no-explicit-any\nexport const y: any = 1;\n",
    );
    let home = tempfile::tempdir().unwrap();
    let (found, _) = checked(root, home.path());
    // Not b.ts's: it says it means it.
    assert_eq!(found, ["no-any src/a.ts:1 -"]);

    write(root, "src/b.ts", "export const y: any = 1;\n");
    let (found, report) = checked(root, home.path());
    assert_eq!(found, ["no-any src/a.ts:1 -", "no-any src/b.ts:1 -"]);
    assert_eq!(report["files"]["computed"], 1, "only b.ts linted again");
}

#[test]
fn the_project_s_oxlint_configuration_decides_too_and_a_change_to_it_lints_again() {
    let tmp = project(&[(
        "oxlint",
        "% What oxlint finds.\nts:lint(File, Line, Rule)\n",
    )]);
    let root = tmp.path();
    write(root, "src/a.ts", "debugger;\nexport const x = 1;\n");
    write(root, "src/b.ts", "export const y = 2;\n");
    let home = tempfile::tempdir().unwrap();
    // Without a configuration, oxlint's defaults: the correctness rules.
    let (found, _) = checked(root, home.path());
    assert_eq!(found, ["oxlint src/a.ts:1 eslint/no-debugger"]);

    write(
        root,
        ".oxlintrc.json",
        "{ \"rules\": { \"no-debugger\": \"off\" } }\n",
    );
    let (found, report) = checked(root, home.path());
    assert_eq!(found, Vec::<String>::new());
    assert_eq!(report["files"]["computed"], 2, "every file linted again");

    let (_, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 0, "and then not");
}

#[test]
fn files_are_linted_only_when_a_rule_reads_what_oxlint_finds() {
    let tmp = project(&[(
        "unresolved",
        "% Relative imports resolve.\nts:unresolved(File, Specifier)\n",
    )]);
    let root = tmp.path();
    write(root, "src/a.ts", "debugger;\n");
    let home = tempfile::tempdir().unwrap();
    let report = json(&anvil(root, home.path(), &["check", "--format", "json"]));
    assert!(report["stages_ms"].get("ts.lint").is_none(), "{report}");
    let facts = anvil(root, home.path(), &["facts", "ts:lint"]);
    assert_eq!(String::from_utf8_lossy(&facts.stdout), "");
}

#[test]
fn an_oxlint_rule_oxlint_doesnt_have_is_an_error_naming_the_closest() {
    let tmp = project(&[(
        "no-any",
        "% No `any`.\nts:lint(File, Line, \"typescript/no-explicit-anyy\")\n",
    )]);
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["check"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("no-any.dl")
            && stderr.contains("`typescript/no-explicit-anyy` isn't one of oxlint's rules")
            && stderr.contains("did you mean `typescript/no-explicit-any`?"),
        "{stderr}"
    );
}

#[test]
fn an_oxlint_rule_that_needs_a_type_checker_is_an_error_not_a_pass() {
    let tmp = project(&[(
        "floating",
        "% Promises are handled.\nts:lint(File, Line, \"typescript/no-floating-promises\")\n",
    )]);
    let home = tempfile::tempdir().unwrap();
    let output = anvil(tmp.path(), home.path(), &["check"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("needs a type checker"), "{stderr}");
}
