//! Zsh summaries and AST facts.

#![cfg(feature = "zsh")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::zsh::{Frontend, Zsh};

const SAMPLE: &str = r#"#!/usr/bin/env zsh
# Build helper.
deploy() {
  print "ok"
}
"#;

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Zsh>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "deploy"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.zsh", SAMPLE);
    let has_node = facts.get("zsh:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "function_definition"))
    });
    assert!(has_node, "expected function_definition in zsh:node");
}
