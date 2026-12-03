//! Datalog summaries and AST facts.

#![cfg(feature = "datalog")]
use semguard_graph::FactValue;
use semguard_lang::Frontend as _;
use semguard_langs::datalog::Datalog;

const PROGRAM: &str = r"% Reachability in a call graph.
edge(a, b).
reach(X, Y) :- edge(X, Y).
reach(X, Z) :- reach(X, Y), edge(Y, Z).
reach(a, Who)
";

#[test]
fn summarizes_and_emits_datalog_ast_facts() {
    let summary = Datalog::summarize(PROGRAM);
    assert!(
        summary.decls.iter().any(|d| d.name == "reach"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Datalog>("reach.dl", PROGRAM);
    let has_rule = facts.get("datalog:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "rule"))
    });
    assert!(has_rule, "expected rule in datalog:node");
}
