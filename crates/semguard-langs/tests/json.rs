//! Json summaries and AST facts.

#![cfg(feature = "json")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::json::{Frontend, Json};

const SAMPLE: &str = r#"{
  "name": "demo",
  "version": "1.0.0"
}
"#;

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Json>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "name"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.json", SAMPLE);
    let has_node = facts.get("json:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "pair"))
    });
    assert!(has_node, "expected pair in json:node");
}
