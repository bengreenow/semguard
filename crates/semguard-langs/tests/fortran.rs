#![cfg(feature = "fortran")]
use semguard_lang::Frontend as _;
use semguard_langs::fortran::Frontend;

#[test]
fn summarizes_fortran_declarations_and_comments() {
    let src = "module shop\n  implicit none\ncontains\n  ! Compute total\n  integer function compute_total(x)\n    integer, intent(in) :: x\n    compute_total = x\n  end function compute_total\nend module shop\n";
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
