#![cfg(feature = "fsharp")]
use semguard_lang::Frontend as _;
use semguard_langs::fsharp::Frontend;

#[test]
fn summarizes_fsharp_declarations_and_comments() {
    let src = "module Shop\nopen System\n// Compute total\nlet computeTotal x = x + 1\n";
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
