#![cfg(feature = "cpp")]
use semguard_lang::Frontend as _;
use semguard_langs::cpp::Frontend;

#[test]
fn summarizes_cpp_classes_methods_namespaces_and_includes() {
    let src = r#"
#include <iostream>
#include "shop/order.hpp"

namespace shop {

class OrderService {
public:
    // Calculate subtotal
    int total() {
        return compute_tax(100);
    }
};

}
"#;
    let summary = Frontend::summarize(src);
    assert!(summary.decls.iter().any(|d| d.name == "shop"));
    assert!(summary.decls.iter().any(|d| d.name == "OrderService"));
    assert!(summary.decls.iter().any(|d| d.name == "total"));
    assert!(summary.refs.iter().any(|r| r.path == ["compute_tax"]));
    assert!(summary.imports.iter().any(|i| i.path == ["shop"]));
    assert_eq!(summary.comments.len(), 1);
}
