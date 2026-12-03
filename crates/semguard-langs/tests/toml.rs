//! Toml summaries and AST facts.

#![cfg(feature = "toml")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::toml::{Frontend, Toml};

const SAMPLE: &str = r#"# Package manifest.
[package]
name = "demo"
version = "0.1.0"
"#;

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Toml>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "package"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.toml", SAMPLE);
    let has_node = facts.get("toml:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "table"))
    });
    assert!(has_node, "expected table in toml:node");
}
