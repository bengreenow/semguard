#![cfg(feature = "asm")]
use semguard_lang::Frontend as _;
use semguard_langs::asm::Frontend;

#[test]
fn summarizes_asm_declarations_and_comments() {
    let src = "; compute sum\n.global add_vals\nadd_vals:\n  add rax, rdi\n  ret\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "add_vals"),
        "expected decl add_vals, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
