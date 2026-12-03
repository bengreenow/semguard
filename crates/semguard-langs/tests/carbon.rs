#![cfg(feature = "carbon")]
use semguard_lang::Frontend as _;
use semguard_langs::carbon::Frontend;

#[test]
fn summarizes_carbon_declarations_and_comments() {
    let src = "package Shop;\nimport Core library \"io\";\n// Compute total\nfn Total(x: i32) -> i32 {\n  return x;\n}\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "Total"),
        "expected decl Total, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
