//! Gleam summaries and AST facts.

#![cfg(feature = "gleam")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::gleam::{Frontend, Gleam};

const SAMPLE: &str = r"import gleam/list
pub fn total(xs: List(Int)) -> Int { list.length(xs) }
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Gleam>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "total"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.gleam", SAMPLE);
    let has_node = facts.get("gleam:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "function"))
    });
    assert!(has_node, "expected function in gleam:node");
}
