#![cfg(feature = "pony")]
use semguard_lang::Frontend as _;
use semguard_langs::pony::Frontend;

#[test]
fn summarizes_pony_declarations_and_comments() {
    let src = "use \"collections\"\n// Compute total\nactor OrderWorker\n  be process(x: U64) =>\n    None\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "process"),
        "expected decl process, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
