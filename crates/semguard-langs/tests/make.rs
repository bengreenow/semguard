#![cfg(feature = "make")]
use semguard_lang::Frontend as _;
use semguard_langs::make::Frontend;

#[test]
fn summarizes_make_declarations_and_comments() {
    let src = "# Build target\n.PHONY: all\nall:\n\techo ok\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "all"),
        "expected decl all, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
