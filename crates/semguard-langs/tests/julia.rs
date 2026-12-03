//! Julia summaries and AST facts.

#![cfg(feature = "julia")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::julia::{Frontend, Julia};

const SAMPLE: &str = r"module Shop
struct Order
  id::Int
end
function cost(x)
  return x + 1
end
end
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Julia>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "cost"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.jl", SAMPLE);
    let has_node = facts.get("julia:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "function_definition"))
    });
    assert!(has_node, "expected function_definition in julia:node");
}
