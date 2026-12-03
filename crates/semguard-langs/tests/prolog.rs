//! Prolog summaries and AST facts.

#![cfg(feature = "prolog")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::prolog::{Frontend, Prolog};

const SAMPLE: &str = r"% Parent relationship.
parent(alice, bob).
ancestor(X, Y) :- parent(X, Y).
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Prolog>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "ancestor"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.pl", SAMPLE);
    let has_node = facts.get("prolog:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "clause"))
    });
    assert!(has_node, "expected clause in prolog:node");
}
