//! Go summaries, resolution, and a file's facts against the project's.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::Project;
use anvil_lang::grammar::summarize;
use anvil_lang::summary::{CommentKind, DeclKind, NameUse};
use anvil_lang_go::{Frontend, Go};

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn load(root: &Path) -> Project<Frontend> {
    anvil_lang::load(root, &FileCache::disabled(), &|_| false, &Inputs::new())
}

fn text(value: &FactValue) -> String {
    match value {
        FactValue::Str(text) => text.to_string(),
        FactValue::Int(n) => n.to_string(),
    }
}

/// `relation`'s rows, each as `a b c`, sorted.
fn rows(facts: &anvil_graph::FactSet, relation: &str) -> Vec<String> {
    let mut rows: Vec<String> = facts
        .get(relation)
        .iter()
        .map(|row| row.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect();
    rows.sort();
    rows
}

fn graph(project: &Project<Frontend>) -> anvil_graph::FactSet {
    let mut graph = Graph::new();
    project.resolve_into(&mut graph, anvil_lang::resolve::Replay::Never);
    core_facts(&graph).facts
}

/// A store package: a struct and its method, an interface, an alias, a constant.
const STORE: &str = r#"// Package store keeps items.
package store

import (
	"fmt"
	db "app/internal/db"
)

// Store keeps items.
type Store struct {
	items []Item
	db.Conn
}

type Getter interface {
	Get(id string) Item
}

type ID = string

const Limit = 10

func (s *Store) Get(id string) Item {
	if id == "" {
		for range s.items {
			if true {
			}
		}
	} else if id == "x" {
	}
	fmt.Println(id)
	return lookup(s.items, id)
}

func lookup(items []Item, id string) Item { return items[0] }
"#;

#[test]
fn a_go_summary_has_its_declarations_and_their_nesting() {
    let summary = summarize::<Go>(STORE);
    let decls: Vec<(DeclKind, &str, Option<u32>)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str(), d.parent))
        .collect();
    assert_eq!(
        decls,
        [
            (DeclKind::Struct, "Store", None),
            (DeclKind::Field, "items", Some(0)),
            (DeclKind::Interface, "Getter", None),
            (DeclKind::Method, "Get", Some(2)),
            (DeclKind::TypeAlias, "ID", None),
            (DeclKind::Variable, "Limit", None),
            (DeclKind::Extension, "Store", None),
            (DeclKind::Method, "Get", Some(6)),
            (DeclKind::Function, "lookup", None),
        ]
    );
    assert_eq!(
        summary.decls[7].nesting, 3,
        "`if` > `for` > `if`, and `else if` is flat"
    );
}

#[test]
fn a_go_summary_has_its_imports_calls_embeddings_and_comments() {
    let summary = summarize::<Go>(STORE);
    let imports: Vec<(&[String], Option<&str>)> = summary
        .imports
        .iter()
        .map(|i| (i.path.as_slice(), i.alias.as_deref()))
        .collect();
    assert_eq!(
        imports,
        [
            (&["fmt".to_owned()][..], None),
            (
                &["app".to_owned(), "internal".to_owned(), "db".to_owned()][..],
                Some("db")
            ),
        ]
    );
    let calls: Vec<(&[String], NameUse)> = summary
        .refs
        .iter()
        .filter(|r| r.kind == NameUse::Call)
        .map(|r| (r.path.as_slice(), r.kind))
        .collect();
    assert!(
        calls.contains(&(&["fmt".to_owned(), "Println".to_owned()][..], NameUse::Call)),
        "{calls:?}"
    );
    assert!(
        calls.contains(&(&["lookup".to_owned()][..], NameUse::Call)),
        "{calls:?}"
    );
    let inherits: Vec<&[String]> = summary
        .refs
        .iter()
        .filter(|r| r.kind == NameUse::Inherit)
        .map(|r| r.path.as_slice())
        .collect();
    assert_eq!(inherits, [&["db".to_owned(), "Conn".to_owned()][..]]);
    assert!(
        !summary
            .refs
            .iter()
            .any(|r| r.path == ["Store"] && r.line == 10),
        "a type's own name isn't a reference to it: {:?}",
        summary.refs
    );
    let comments: Vec<(CommentKind, &str)> = summary
        .comments
        .iter()
        .map(|c| (c.kind, c.text.as_str()))
        .collect();
    assert_eq!(
        comments,
        [
            (CommentKind::Line, "Package store keeps items."),
            (CommentKind::Line, "Store keeps items."),
        ]
    );
    assert_eq!(summary.error, None);
}

#[test]
fn a_go_summary_has_its_constructs_as_written_and_its_calls_arguments() {
    let summary = summarize::<Go>(
        "package main\n\nimport (\n\t\"context\"\n\t\"fmt\"\n\t\"log\"\n\t\"os\"\n\t\"time\"\n)\n\nfunc run(v any, w interface{}) error {\n\tif err := do(); err != nil {\n\t}\n\tif err != nil {\n\t\treturn err\n\t}\n\tfmt.Println(v)\n\tprintln(w)\n\ttime.Sleep(1)\n\t_ = context.TODO()\n\tpanic(\"no\")\n}\n\nfunc main() {\n\tif run(nil, nil) != nil {\n\t\tlog.Fatal(\"x\")\n\t}\n\tos.Exit(1)\n}\n",
    );
    let sites: Vec<String> = summary.sites.iter().map(written).collect();
    assert_eq!(
        sites,
        [
            "package@1 name=package_identifier:main/0",
            "type_name@11 name=type_identifier:any/0",
            "interface@11 body=interface_type:interface{}/0",
            "type_name@11 name=type_identifier:error/0",
            "if@12 condition=binary_expression:err != nil/2 body=block:/0",
            "if@14 condition=binary_expression:err != nil/2 body=block:/1",
            "if@25 condition=binary_expression:run(nil, nil) != nil/2 body=block:/1",
        ]
    );
    assert_eq!(summary.sites[0].scope, None, "`package main` is the file's");
    let calls: Vec<(&str, u32, u32)> = summary
        .callees
        .iter()
        .map(|c| (c.callee.as_str(), c.arguments, c.line))
        .collect();
    assert_eq!(
        calls,
        [
            ("do", 0, 12),
            ("fmt.Println", 1, 17),
            ("println", 1, 18),
            ("time.Sleep", 1, 19),
            ("context.TODO", 0, 20),
            ("panic", 1, 21),
            ("run", 2, 25),
            ("log.Fatal", 1, 26),
            ("os.Exit", 1, 28),
        ]
    );
}

/// A construct as `kind@line role=node:text/children ...`.
fn written(site: &anvil_lang::summary::Site) -> String {
    let parts: Vec<String> = site
        .parts
        .iter()
        .map(|p| format!("{}={}:{}/{}", p.role, p.node, p.text, p.children))
        .collect();
    format!("{}@{} {}", site.kind, site.line, parts.join(" "))
}

#[test]
fn names_resolve_through_receivers_and_imports() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "go.mod", "module example.com/app\n");
    write(
        root,
        "internal/store/store.go",
        "package store\n\ntype Store struct{}\n\nfunc New() *Store { return &Store{} }\n",
    );
    write(
        root,
        "internal/store/get.go",
        "package store\n\nfunc (s *Store) Get(id string) string { return id }\n",
    );
    write(
        root,
        "cmd/app/main.go",
        "package main\n\nimport \"example.com/app/internal/store\"\n\nfunc main() {\n\ts := store.New()\n\ts.Get(\"a\")\n}\n",
    );
    let facts = graph(&load(root));
    let refs = rows(&facts, "ref");
    let expected = [
        "cmd/app/main.go go:internal/store use cmd/app/main.go 3",
        "cmd/app/main.go#main internal/store/store.go#New call cmd/app/main.go 6",
        "cmd/app/main.go#main internal/store/get.go#Store.Get method cmd/app/main.go 7",
    ];
    for row in expected {
        assert!(refs.contains(&row.to_owned()), "{row} not in {refs:#?}");
    }
    let symbols = rows(&facts, "symbol");
    assert!(
        symbols
            .iter()
            .any(|s| s.starts_with("go:internal/store ") && s.ends_with(" package store")),
        "{symbols:#?}"
    );
}

#[test]
fn a_files_facts_name_its_symbols_as_the_projects_do() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "a/a.go",
        "package a\n\ntype A struct{}\n\nfunc (x A) F() { G() }\n",
    );
    write(root, "a/b.go", "package a\n\nfunc G() {}\n");
    let project = load(root);
    let all = graph(&project);
    for source in &project.sources {
        let facts = source.facts();
        for relation in anvil_lang::facts::OF_A_FILE {
            let project_rows = rows(&all, relation);
            for row in rows(&facts, relation) {
                assert!(
                    project_rows.contains(&row),
                    "{}: {relation} {row} isn't the project's",
                    source.name
                );
            }
        }
    }
}

#[test]
fn a_go_file_that_does_not_parse_says_where_it_first_does_not() {
    let summary =
        summarize::<Go>("package main\n\nfunc ok() {}\n\nfunc main() {\n\tx := ]\n}\n\nfunc (\n");
    assert_eq!(summary.error.as_deref(), Some("doesn't parse at line 5"));
}
