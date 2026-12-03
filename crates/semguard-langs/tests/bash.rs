//! Bash summaries, resolution, and AST/comment facts.

#![cfg(feature = "bash")]
use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::Project;
use semguard_lang::grammar::summarize;
use semguard_lang::summary::{CommentKind, DeclKind, NameUse};
use semguard_langs::bash::{Bash, Frontend};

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

const DEPLOY: &str = r#"#!/usr/bin/env bash
set -euo pipefail

# Deploy the release artifact.
source "./lib/common.sh"

deploy_all() {
  log_info "starting"
}

deploy_all
"#;

#[test]
fn a_bash_summary_has_its_declarations_and_comments() {
    let summary = summarize::<Bash>(DEPLOY);
    let decls: Vec<(DeclKind, &str)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str()))
        .collect();
    assert!(
        decls.contains(&(DeclKind::Function, "deploy_all")),
        "decls={decls:?}"
    );
    assert!(
        summary
            .refs
            .iter()
            .any(|u| u.path.last().map(String::as_str) == Some("log_info")
                && u.kind == NameUse::Call),
        "refs={:?}",
        summary.refs
    );
    assert!(
        summary
            .comments
            .iter()
            .any(|c| c.kind == CommentKind::Line && c.text.contains("Deploy")),
        "comments={:?}",
        summary.comments
    );
}

#[test]
fn cross_directory_source_resolves_references() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "lib/common.sh",
        "#!/usr/bin/env bash\nlog_info() {\n  printf '%s\\n' \"$1\"\n}\n",
    );
    write(dir.path(), "bin/deploy.sh", DEPLOY);

    let facts = graph(&load(dir.path()));
    let refs = rows(&facts, "ref");
    assert!(
        refs.iter()
            .any(|r| r.contains("deploy_all") && r.contains("log_info")),
        "expected cross-directory ref, got: {refs:?}"
    );
}

#[test]
fn bash_ast_facts_expose_nodes() {
    let facts = semguard_lang::file_facts::<Frontend>("deploy.sh", DEPLOY);
    let nodes = rows(&facts, "bash:node");
    assert!(
        nodes.iter().any(|n| n.contains("function_definition")),
        "nodes={nodes:?}"
    );
}
