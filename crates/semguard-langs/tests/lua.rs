//! Lua summaries and AST facts.

#![cfg(feature = "lua")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::lua::{Frontend, Lua};

const SAMPLE: &str = r"local M = {}
function M.add(a, b)
  return a + b
end
return M
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Lua>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "add"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.lua", SAMPLE);
    let has_node = facts.get("lua:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "function_declaration"))
    });
    assert!(has_node, "expected function_declaration in lua:node");
}
