#![cfg(feature = "d")]
use semguard_lang::Frontend as _;
use semguard_langs::d::Frontend;

#[test]
fn summarizes_d_declarations_and_comments() {
    let src = "import std.stdio;\n// Compute total\nint computeTotal(int x) {\n    return x;\n}\n";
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
