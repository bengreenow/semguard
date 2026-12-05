//! Group the advice in the default report, not the occurrences a person needs to fix.

use std::fmt::Write as _;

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

const SORT: &str = "warning[typescript/sort-has-comparator]";
const ADVICE: &str = "Pass a comparator to .sort(); by default it compares values as strings.";

#[test]
fn every_warning_has_a_row_even_when_two_edits_share_a_line() {
    let project = project();
    let root = project.path();
    let home = tempfile::tempdir().unwrap();
    for (name, source) in [
        (
            "push-delivery",
            "a.sort();\nb.sort();\nc.sort();\nd.sort();\ne.sort();\n",
        ),
        ("fragments", "left.sort(); right.sort();\n"),
        ("apps-e2e", "ids.sort();\n"),
        ("assets", "ids.sort();\n"),
        ("rich-notifications", "ids.sort();\n"),
        ("session-storage", "ids.sort();\n"),
    ] {
        write(root, &format!("tests/{name}.test.ts"), source);
    }
    let check = semguard(root, home.path(), &["check"]);
    assert!(check.status.success(), "{check:?}");
    let text = String::from_utf8(check.stdout).unwrap();
    let mut expected = String::new();
    for (name, count, rows) in [
        ("apps-e2e", "", "    1:1-1:11  ids.sort()"),
        ("assets", "", "    1:1-1:11  ids.sort()"),
        (
            "fragments",
            " ×2",
            "    1:1-1:12  left.sort()\n    1:14-1:26  right.sort()",
        ),
        (
            "push-delivery",
            " ×5",
            "    1:1-1:9  a.sort()\n    2:1-2:9  b.sort()\n    3:1-3:9  c.sort()\n    4:1-4:9  d.sort()\n    5:1-5:9  e.sort()",
        ),
        ("rich-notifications", "", "    1:1-1:11  ids.sort()"),
        ("session-storage", "", "    1:1-1:11  ids.sort()"),
    ] {
        writeln!(
            expected,
            "tests/{name}.test.ts\n  {SORT}{count}\n  {ADVICE}\n\n{rows}\n"
        )
        .unwrap();
    }
    let (body, footer) = text.split_once("11 violations").unwrap();
    assert_eq!(body, expected);
    assert!(footer.starts_with(" (0 errors, 11 warnings)"), "{footer}");
}

#[test]
fn multiple_warning_rules_share_a_file_heading_after_streamed_errors() {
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
    let grouped = run(&["check"]);
    let (errors, warnings) = grouped.split_once("\nsrc/noisy.ts\n").unwrap();
    assert_eq!(
        errors.matches("error[typescript/no-empty-catch]").count(),
        1,
        "{errors}"
    );
    assert!(
        !errors.contains("warning[") && !warnings.contains("error["),
        "{grouped}"
    );
    assert_eq!(warnings.matches("warning[").count(), 2, "{warnings}");
    assert!(!warnings.contains("src/noisy.ts"), "{warnings}");
    assert!(
        warnings.starts_with("  warning[typescript/no-console] ×2\n"),
        "{warnings}"
    );
    assert!(
        warnings.contains(&format!("  {SORT} ×9\n  {ADVICE}\n")),
        "{warnings}"
    );
    assert_eq!(warnings.matches("[2, 1].sort()").count(), 9, "{warnings}");
    assert_eq!(warnings.matches("console.log(1)").count(), 2, "{warnings}");
    assert!(
        !warnings.contains("Call:") && !warnings.contains("~e"),
        "{warnings}"
    );
    assert!(warnings.contains("1 error, 11 warnings"), "{warnings}");

    let full = run(&["check", "--format", "full"]);
    assert_eq!(full.matches("warning[").count(), 11, "{full}");
    assert_eq!(full.matches("error[").count(), 1, "{full}");
    assert!(
        full.contains("[2, 1].sort()") && !full.contains("Call:"),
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
fn a_project_warning_without_a_site_has_no_invented_line() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let home = tempfile::tempdir().unwrap();
    write(root, "package.json", "{}");
    write(root, "semguard.toml", "[rules]\nwarn = [\"policy\"]\n");
    write(
        root,
        ".semguard/rules/policy.dl",
        "% Name the responsible team.\nteam(\"alpha\"). team(\"beta\").\nteam(Team)\n",
    );
    let check = semguard(root, home.path(), &["check"]);
    assert!(check.status.success());
    let text = String::from_utf8(check.stdout).unwrap();
    assert!(text.starts_with("(project)\n  warning[policy] ×2\n  Name the responsible team.\n\n    (no source location)\n    (no source location)\n"), "{text}");
    assert!(!text.contains("Team:"), "{text}");

    let full = semguard(root, home.path(), &["check", "--format", "full"]);
    let text = String::from_utf8(full.stdout).unwrap();
    assert!(
        text.contains("Team: alpha") && text.contains("Team: beta"),
        "{text}"
    );
}

#[test]
fn a_line_only_row_keeps_its_own_suppression_note() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let home = tempfile::tempdir().unwrap();
    write(root, "package.json", "{}");
    write(root, "semguard.toml", "[rules]\nwarn = [\"order\"]\n");
    write(
        root,
        ".semguard/rules/order.dl",
        "% Supply an order.\n%\n% semguard-ignore: reason\nfound(File, Line) :- ts:expr(_, _, call, sort, File, Line).\nfound(File, Line)\n",
    );
    write(
        root,
        "a.ts",
        "a.sort();\n// semguard: -order\nb.sort();\n// semguard: -order -- known order\nc.sort();\n",
    );
    let output = semguard(root, home.path(), &["check"]);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let (body, footer) = text.split_once("2 violations").unwrap();
    assert_eq!(
        body,
        "a.ts\n  warning[order] ×2\n  Supply an order.\n\n    1\n    3\n      note: `order` requires a reason to be ignored (e.g. `semguard: -order -- <reason>`).\n\n"
    );
    assert!(footer.starts_with(" (0 errors, 2 warnings)"), "{footer}");
}
