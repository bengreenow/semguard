#![cfg(feature = "dart")]
use semguard_lang::Frontend as _;
use semguard_langs::dart::Frontend;

#[test]
fn summarizes_dart_declarations_and_comments() {
    let src = "import 'dart:math';\n// Compute total\nint computeTotal(int x) {\n  return x;\n}\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "computeTotal"),
        "expected decl computeTotal, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
