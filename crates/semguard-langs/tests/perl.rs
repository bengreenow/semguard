#![cfg(feature = "perl")]
use semguard_lang::Frontend as _;
use semguard_langs::perl::Frontend;

#[test]
fn summarizes_perl_declarations_and_comments() {
    let src =
        "package Shop;\nuse strict;\n# Compute total\nsub compute_total {\n    return 1;\n}\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "compute_total"),
        "expected decl compute_total, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
