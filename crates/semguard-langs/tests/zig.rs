//! Zig summaries and AST facts.

#![cfg(feature = "zig")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::zig::{Frontend, Zig};

const SAMPLE: &str = r#"const std = @import("std");
pub fn add(a: i32, b: i32) i32 { return a + b; }
"#;

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Zig>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "add"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.zig", SAMPLE);
    let has_node = facts.get("zig:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "function_declaration"))
    });
    assert!(has_node, "expected function_declaration in zig:node");
}
