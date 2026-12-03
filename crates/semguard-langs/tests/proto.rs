//! Proto summaries and AST facts.

#![cfg(feature = "proto")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::proto::{Frontend, Proto};

const SAMPLE: &str = r#"syntax = "proto3";
package shop.v1;
message Order { string id = 1; }
"#;

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Proto>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "Order"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.proto", SAMPLE);
    let has_node = facts.get("proto:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "message"))
    });
    assert!(has_node, "expected message in proto:node");
}
