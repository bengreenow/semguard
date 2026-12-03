//! Nix summaries and AST facts.

#![cfg(feature = "nix")]
use semguard_graph::FactValue;
use semguard_lang::grammar::summarize;
use semguard_langs::nix::{Frontend, Nix};

const SAMPLE: &str = r"{ pkgs ? import <nixpkgs> {} }:
let
  pkg = pkgs.hello;
in
{ inherit pkg; }
";

#[test]
fn summarizes_and_emits_ast_facts() {
    let summary = summarize::<Nix>(SAMPLE);
    assert!(
        summary.decls.iter().any(|d| d.name == "pkg"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Frontend>("sample.nix", SAMPLE);
    let has_node = facts.get("nix:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "binding"))
    });
    assert!(has_node, "expected binding in nix:node");
}
