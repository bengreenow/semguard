//! PHP summaries, resolution, and AST/comment facts.

#![cfg(feature = "php")]
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::Project;
use semguard_lang::grammar::summarize;
use semguard_lang::summary::{CommentKind, DeclKind, NameUse};
use semguard_langs::php::{Frontend, Php};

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

const ORDER: &str = r"<?php
namespace App\Shop;

use App\Pricing\Prices;

/** An order with lines. */
class Order extends Base implements Saver {
    private array $lines;

    // Total cost in cents.
    public function cost(): int {
        return Prices::total($this->lines);
    }
}

interface Saver {
    public function save(): void;
}
";

#[test]
fn a_php_summary_has_its_declarations_and_comments() {
    let summary = summarize::<Php>(ORDER);
    let decls: Vec<(DeclKind, &str)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str()))
        .collect();
    assert!(
        decls.contains(&(DeclKind::Class, "Order")),
        "decls={decls:?}"
    );
    assert!(
        decls.contains(&(DeclKind::Field, "lines")),
        "decls={decls:?}"
    );
    assert!(
        decls.contains(&(DeclKind::Method, "cost")),
        "decls={decls:?}"
    );
    assert!(
        decls.contains(&(DeclKind::Interface, "Saver")),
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
            .any(|c| c.kind == CommentKind::Line && c.text.contains("Total cost")),
        "comments={:?}",
        summary.comments
    );
}

#[test]
fn cross_namespace_use_resolves_references() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "src/Pricing/Prices.php",
        "<?php\nnamespace App\\Pricing;\nclass Prices {\n    public static function total(array $lines): int { return 0; }\n}\n",
    );
    write(dir.path(), "src/Shop/Order.php", ORDER);

    let facts = graph(&load(dir.path()));
    let refs = rows(&facts, "ref");
    assert!(
        refs.iter()
            .any(|r| r.contains("Order.cost") && r.contains("Prices.total")),
        "expected cross-namespace ref, got: {refs:?}"
    );
}

#[test]
fn php_ast_facts_expose_nodes() {
    let facts = semguard_lang::file_facts::<Frontend>("Order.php", ORDER);
    let nodes = rows(&facts, "php:node");
    assert!(
        nodes.iter().any(|n| n.contains("class_declaration")),
        "nodes={nodes:?}"
    );
}
