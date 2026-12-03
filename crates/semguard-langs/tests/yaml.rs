//! Yaml summaries and AST facts.

#![cfg(feature = "yaml")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::yaml::{Frontend, Yaml};

const SAMPLE: &str = r"# Service config.
name: demo
replicas: 3
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Yaml>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "name"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.yaml", SAMPLE);
    let has_node = facts.get("yaml:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "block_mapping_pair"))
    });
    assert!(has_node, "expected block_mapping_pair in yaml:node");
}
