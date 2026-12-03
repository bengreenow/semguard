#![cfg(feature = "wasm")]
use semguard_lang::Frontend as _;
use semguard_langs::wasm::Frontend;

#[test]
fn summarizes_wasm_declarations_and_comments() {
    let src = "(module\n  ;; Compute total\n  (func $compute_total (param i32) (result i32)\n    local.get 0))\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "$compute_total"),
        "expected decl $compute_total, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
