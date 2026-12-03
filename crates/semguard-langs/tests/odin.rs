//! Odin summaries and AST facts.

#![cfg(feature = "odin")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::odin::{Frontend, Odin};

const SAMPLE: &str = r"package shop
Order :: struct { id: int }
cost :: proc(x: int) -> int { return x }
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Odin>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "cost"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.odin", SAMPLE);
    let has_node = facts.get("odin:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "procedure_declaration"))
    });
    assert!(has_node, "expected procedure_declaration in odin:node");
}
