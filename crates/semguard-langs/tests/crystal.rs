#![cfg(feature = "crystal")]
use semguard_lang::Frontend as _;
use semguard_langs::crystal::Frontend;

#[test]
fn summarizes_crystal_declarations_and_comments() {
    let src = "require \"./order\"\n# Compute total\nclass OrderService\n  def total(x)\n    x\n  end\nend\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "total"),
        "expected decl total, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
