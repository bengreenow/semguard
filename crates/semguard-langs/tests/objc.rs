#![cfg(feature = "objc")]
use semguard_lang::Frontend as _;
use semguard_langs::objc::Frontend;

#[test]
fn summarizes_objc_declarations_and_comments() {
    let src = "#import <Foundation/Foundation.h>\n// Compute total\nint computeTotal(int x) {\n    return x;\n}\n";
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
