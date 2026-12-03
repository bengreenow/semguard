//! Rescript summaries and AST facts.

#![cfg(feature = "rescript")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::rescript::{Frontend, Rescript};

const SAMPLE: &str = r"open Belt
type order = { id: int }
let cost = (x: int) => x + 1
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Rescript>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "cost"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.res", SAMPLE);
    let has_node = facts.get("rescript:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "let_binding"))
    });
    assert!(has_node, "expected let_binding in rescript:node");
}
