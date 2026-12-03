//! OCaml summaries, resolution, and AST/comment facts.

#![cfg(feature = "ocaml")]
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::Project;
use semguard_lang::grammar::summarize;
use semguard_lang::summary::{CommentKind, DeclKind, NameUse};
use semguard_langs::ocaml::{Frontend, Ocaml};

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

const ORDER: &str = r"(** An order with lines. *)
open Pricing

type order = { items : int list }

(* Total cost in cents. *)
let cost items = total items
";

#[test]
fn an_ocaml_summary_has_its_declarations_and_comments() {
    let summary = summarize::<Ocaml>(ORDER);
    let decls: Vec<(DeclKind, &str)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str()))
        .collect();
    assert!(
        decls.contains(&(DeclKind::TypeAlias, "order")),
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
            .any(|c| c.kind == CommentKind::Doc && c.text.contains("An order")),
        "comments={:?}",
        summary.comments
    );
    assert!(
        summary
            .comments
            .iter()
            .any(|c| c.kind == CommentKind::Block && c.text.contains("Total cost")),
        "comments={:?}",
        summary.comments
    );
}

#[test]
fn cross_module_open_resolves_references() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "lib/pricing/prices.ml",
        "let total xs = List.length xs\n",
    );
    write(dir.path(), "lib/shop/order.ml", ORDER);

    let facts = graph(&load(dir.path()));
    let refs = rows(&facts, "ref");
    assert!(
        refs.iter()
            .any(|r| r.contains("cost") && r.contains("total")),
        "expected cross-module ref, got: {refs:?}"
    );
}

#[test]
fn ocaml_ast_facts_expose_nodes() {
    let facts = semguard_lang::file_facts::<Frontend>("order.ml", ORDER);
    let nodes = rows(&facts, "ocaml:node");
    assert!(
        nodes.iter().any(|n| n.contains("value_definition")),
        "nodes={nodes:?}"
    );
}
