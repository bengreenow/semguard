#![cfg(feature = "mojo")]
use semguard_lang::Frontend as _;
use semguard_langs::mojo::Frontend;

#[test]
fn summarizes_mojo_declarations_and_comments() {
    let src =
        "from math import sqrt\n# Compute total\nfn compute_total(x: Int) -> Int:\n    return x\n";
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
