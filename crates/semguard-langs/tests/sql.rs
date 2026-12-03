//! Sql summaries and AST facts.

#![cfg(feature = "sql")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::sql::{Frontend, Sql};

const SAMPLE: &str = r"-- Orders table.
CREATE TABLE orders (id INT PRIMARY KEY);
SELECT id FROM orders;
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Sql>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "orders"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.sql", SAMPLE);
    let has_node = facts.get("sql:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "create_table"))
    });
    assert!(has_node, "expected create_table in sql:node");
}
