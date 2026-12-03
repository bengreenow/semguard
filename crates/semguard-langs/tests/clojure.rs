#![cfg(feature = "clojure")]
use semguard_lang::Frontend as _;
use semguard_langs::clojure::Frontend;

#[test]
fn summarizes_clojure_declarations_and_comments() {
    let src = "(ns shop.core)\n; Compute total\n(defn compute-total [x]\n  (+ x 1))\n";
    let summary = Frontend::summarize(src);
    assert!(
        summary.decls.iter().any(|d| d.name == "compute-total"),
        "expected decl compute-total, got {:?}",
        summary.decls
    );
    assert!(
        !summary.comments.is_empty(),
        "expected at least one comment"
    );
}
