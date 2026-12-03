#![cfg(feature = "c")]
use semguard_lang::Frontend as _;
use semguard_langs::c::Frontend;

#[test]
fn summarizes_c_functions_structs_includes_and_comments() {
    let src = r#"
#include <stdio.h>
#include "shop/order.h"

/* Order record */
struct Order {
    int id;
};

// Computes total price
int compute_total(struct Order *o) {
    return helper(o->id);
}
"#;
    let summary = Frontend::summarize(src);
    assert!(summary.decls.iter().any(|d| d.name == "Order"));
    assert!(summary.decls.iter().any(|d| d.name == "compute_total"));
    assert!(summary.refs.iter().any(|r| r.path == ["helper"]));
    assert!(summary.imports.iter().any(|i| i.path == ["shop"]));
    assert_eq!(summary.comments.len(), 2);
}
