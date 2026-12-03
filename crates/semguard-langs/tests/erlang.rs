//! Erlang summaries, resolution, and AST/comment facts.

#![cfg(feature = "erlang")]
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::Project;
use semguard_lang::grammar::summarize;
use semguard_lang::summary::{CommentKind, DeclKind, NameUse};
use semguard_langs::erlang::{Erlang, Frontend};

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn load(root: &Path) -> Project<Frontend> {
    semguard_lang::load(root, &FileCache::disabled(), &|_| false, &Inputs::new())
}

fn text(value: &FactValue) -> String {
    match value {
        FactValue::Str(text) => text.to_string(),
        FactValue::Int(n) => n.to_string(),
    }
}

fn rows(facts: &semguard_graph::FactSet, relation: &str) -> Vec<String> {
    let mut rows: Vec<String> = facts
        .get(relation)
        .iter()
        .map(|row| row.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect();
    rows.sort();
    rows
}

fn graph(project: &Project<Frontend>) -> semguard_graph::FactSet {
    let mut graph = Graph::new();
    project.resolve_into(&mut graph, semguard_lang::resolve::Replay::Never);
    core_facts(&graph).facts
}

const ORDER: &str = r"%% Order service module.
-module(order).
-export([cost/1]).
-import(pricing, [total/1]).

-record(line, {price :: integer()}).

% Total cost in cents.
cost(Lines) ->
    total(Lines).
";

#[test]
fn an_erlang_summary_has_its_declarations_and_comments() {
    let summary = summarize::<Erlang>(ORDER);
    let decls: Vec<(DeclKind, &str)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str()))
        .collect();
    assert!(
        decls.contains(&(DeclKind::Module, "order")),
        "decls={decls:?}"
    );
    assert!(
        decls.contains(&(DeclKind::Struct, "line")),
        "decls={decls:?}"
    );
    assert!(
        decls.contains(&(DeclKind::Function, "cost")),
        "decls={decls:?}"
    );
    assert!(
        summary
            .refs
            .iter()
            .any(|u| u.path.last().map(String::as_str) == Some("total") && u.kind == NameUse::Call),
        "refs={:?}",
        summary.refs
    );
    assert!(
        summary
            .comments
            .iter()
            .any(|c| c.kind == CommentKind::Doc && c.text.contains("Order service")),
        "comments={:?}",
        summary.comments
    );
    assert!(
        summary
            .comments
            .iter()
            .any(|c| c.kind == CommentKind::Line && c.text.contains("Total cost")),
        "comments={:?}",
        summary.comments
    );
}

#[test]
fn cross_module_import_resolves_references() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "src/pricing/pricing.erl",
        "-module(pricing).\n-export([total/1]).\ntotal(Lines) -> length(Lines).\n",
    );
    write(dir.path(), "src/shop/order.erl", ORDER);

    let facts = graph(&load(dir.path()));
    let refs = rows(&facts, "ref");
    assert!(
        refs.iter()
            .any(|r| r.contains("cost") && r.contains("total")),
        "expected cross-module ref, got: {refs:?}"
    );
}

#[test]
fn erlang_ast_facts_expose_nodes() {
    let facts = semguard_lang::file_facts::<Frontend>("order.erl", ORDER);
    let nodes = rows(&facts, "erlang:node");
    assert!(
        nodes.iter().any(|n| n.contains("fun_decl")),
        "nodes={nodes:?}"
    );
}
