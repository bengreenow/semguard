//! The human view samples noisy rules, not the report that determines the exit code.

use super::{json, semguard, write};

fn project() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    write(
        root,
        "semguard.toml",
        "[rules]\npacks = [\"typescript\"]\nwarn = [\"typescript/sort-has-comparator\", \"typescript/no-console\"]\ndeny = [\"typescript/no-empty-catch\"]\n",
    );
    write(root, "package.json", r#"{"name":"shop"}"#);
    project
}

#[test]
fn repeated_warnings_are_counted_without_hiding_errors_or_changing_other_formats() {
    let project = project();
    let root = project.path();
    let home = tempfile::tempdir().unwrap();
    let code = format!(
        "export function pay(charge: () => void) {{\n{}{}  try {{ charge(); }} catch {{}}\n}}\n",
        "  [2, 1].sort();\n".repeat(9),
        "  console.log(1);\n".repeat(2)
    );
    write(root, "src/noisy.ts", &code);
    let run = |args: &[&str]| {
        let output = semguard(root, home.path(), args);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let compact = run(&["check"]);
    assert_eq!(compact.matches("warning[").count(), 2, "{compact}");
    assert_eq!(
        compact.matches("error[typescript/no-empty-catch]").count(),
        1,
        "{compact}"
    );
    assert!(
        compact.find("error[").unwrap() < compact.find("warning[").unwrap(),
        "{compact}"
    );
    assert!(
        compact.contains("9×") && compact.contains("2×"),
        "{compact}"
    );
    assert!(
        !compact.contains("Call:") && !compact.contains("~e"),
        "{compact}"
    );
    assert!(
        compact.contains("1 error, 11 warnings")
            && compact.contains("semguard check --format full"),
        "{compact}"
    );

    let full = run(&["check", "--format", "full"]);
    assert_eq!(full.matches("warning[").count(), 11, "{full}");
    assert!(
        full.contains("[2, 1].sort()")
            && !full.contains("Call:")
            && !full.contains("Warnings by frequency"),
        "{full}"
    );
    let report = semguard(root, home.path(), &["check", "--format", "json"]);
    assert_eq!(json(&report)["counts"]["warnings"], 11);
    assert_eq!(
        run(&["check", "--format", "github"])
            .matches("::warning ")
            .count(),
        11
    );
}

#[test]
fn a_small_warning_only_report_shows_every_location_and_succeeds() {
    let project = project();
    let root = project.path();
    write(
        root,
        "src/noisy.ts",
        "export function log() {\n  console.log(1);\n  console.log(2);\n}\n",
    );
    let home = tempfile::tempdir().unwrap();
    let output = semguard(root, home.path(), &["check"]);
    assert!(output.status.success());
    let compact = String::from_utf8(output.stdout).unwrap();
    assert!(
        compact.contains("src/noisy.ts:2:3-2:17  warning[")
            && compact.contains("src/noisy.ts:3:3-3:17  warning["),
        "{compact}"
    );
    assert!(
        !compact.contains("Call:") && !compact.contains("--format full"),
        "{compact}"
    );
}
