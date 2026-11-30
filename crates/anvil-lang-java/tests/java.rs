//! Java summaries, resolution, and a file's facts against the project's.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::Project;
use anvil_lang::grammar::summarize;
use anvil_lang::summary::{CommentKind, DeclKind, NameUse};
use anvil_lang_java::{Frontend, Java};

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

/// A class with a field, a constructor, methods, a nested enum and interface.
const ORDER: &str = r"package com.acme.shop;

import java.util.List;
import static com.acme.shop.Prices.total;

/** An order: its lines. */
public class Order extends Base implements Comparable<Order> {
    private final List<Line> lines;

    public Order(List<Line> lines) {
        this.lines = lines;
    }

    // What it costs, in cents.
    public int cost() {
        int sum = 0;
        for (Line line : lines) {
            if (line.price() > 0) {
                sum += line.price();
            } else if (line.free()) {
                continue;
            }
        }
        return total(lines) + sum;
    }

    enum Kind { RETAIL, WHOLESALE }

    interface Saver {
        void save(Order order);
    }
}
";

#[test]
fn a_java_summary_has_its_declarations_and_their_nesting() {
    let summary = summarize::<Java>(ORDER);
    let decls: Vec<(DeclKind, &str, Option<u32>)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str(), d.parent))
        .collect();
    assert_eq!(
        decls,
        [
            (DeclKind::Class, "Order", None),
            (DeclKind::Field, "lines", Some(0)),
            (DeclKind::Constructor, "Order", Some(0)),
            (DeclKind::Method, "cost", Some(0)),
            (DeclKind::Enum, "Kind", Some(0)),
            (DeclKind::Field, "RETAIL", Some(4)),
            (DeclKind::Field, "WHOLESALE", Some(4)),
            (DeclKind::Interface, "Saver", Some(0)),
            (DeclKind::Method, "save", Some(7)),
        ]
    );
    assert_eq!(
        summary.decls[3].nesting, 2,
        "`for` > `if`, and `else if` is flat"
    );
}

#[test]
fn a_java_summary_has_its_imports_calls_inheritance_and_comments() {
    let summary = summarize::<Java>(ORDER);
    let imports: Vec<String> = summary.imports.iter().map(|i| i.path.join(".")).collect();
    assert_eq!(imports, ["java.util", "com.acme.shop"]);
    let inherits: Vec<&str> = summary
        .refs
        .iter()
        .filter(|r| r.kind == NameUse::Inherit)
        .map(|r| r.path[0].as_str())
        .collect();
    assert_eq!(inherits, ["Base", "Comparable"]);
    assert!(
        summary
            .refs
            .iter()
            .any(|r| r.kind == NameUse::Type && r.path == ["Order"]),
        "`Comparable<Order>` uses `Order`"
    );
    let calls: Vec<&str> = summary.calls.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(calls, ["price", "price", "free"], "calls on a value");
    assert!(
        summary
            .refs
            .iter()
            .any(|r| r.kind == NameUse::Call && r.path == ["total"]),
        "`total(lines)`, imported statically"
    );
    let comments: Vec<(CommentKind, &str)> = summary
        .comments
        .iter()
        .map(|c| (c.kind, c.text.as_str()))
        .collect();
    assert_eq!(
        comments,
        [
            (CommentKind::Doc, "An order: its lines."),
            (CommentKind::Line, "What it costs, in cents."),
        ]
    );
}

#[test]
fn a_java_summary_has_its_constructs_as_written_and_its_calls_arguments() {
    let summary = summarize::<Java>(
        r#"package app;

@SuppressWarnings("all")
class App {
    void run() throws Exception {
        try {
            go();
        } catch (Exception e) {
        } catch (IllegalStateException | Throwable t) {
            t.printStackTrace();
        } catch (NullPointerException ignored) {
        }
        System.out.println("done");
        Thread.sleep(10);
        Runtime.getRuntime().halt(1);
        throw new UnsupportedOperationException("Not implemented yet");
    }

    public static void main(String[] args) {
        System.exit(0);
    }

    @Override
    public Object clone() throws Exception {
        return this;
    }
}
"#,
    );
    let sites: Vec<String> = summary.sites.iter().map(written).collect();
    assert_eq!(
        sites,
        [
            r#"annotation@3 name=identifier:SuppressWarnings/0 arguments=annotation_argument_list:("all")/1"#,
            "method@5 name=identifier:run/0",
            "throws@5 type=type_identifier:Exception/0",
            "try@6 ",
            "catch@8 type=type_identifier:Exception/0 name=identifier:e/0 body=block:/0",
            "catch@9 type=type_identifier:IllegalStateException/0 type=type_identifier:Throwable/0 name=identifier:t/0 body=block:/1",
            "catch@11 type=type_identifier:NullPointerException/0 name=identifier:ignored/0 body=block:/0",
            r#"throw@16 type=type_identifier:UnsupportedOperationException/0 message=string_literal:"Not implemented yet"/1"#,
            "method@19 modifier=public:public/0 modifier=static:static/0 name=identifier:main/0",
            "method@23 modifier=marker_annotation:@Override/1 modifier=public:public/0 name=identifier:clone/0",
            "annotation@23 name=identifier:Override/0",
            "throws@24 type=type_identifier:Exception/0",
        ]
    );
    let calls: Vec<(&str, u32, u32)> = summary
        .callees
        .iter()
        .map(|c| (c.callee.as_str(), c.arguments, c.line))
        .collect();
    assert_eq!(
        calls,
        [
            ("go", 0, 7),
            ("t.printStackTrace", 0, 10),
            ("System.out.println", 1, 13),
            ("Thread.sleep", 1, 14),
            ("Runtime.getRuntime", 0, 15),
            ("Runtime.getRuntime().halt", 1, 15),
            ("System.exit", 1, 20),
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
fn names_resolve_across_a_package_its_source_roots_and_imports() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "pom.xml", "<project/>\n");
    write(
        root,
        "src/main/java/com/acme/store/Store.java",
        "package com.acme.store;\n\npublic class Store {\n    public static Store open() { return new Store(); }\n    public String get(String id) { return id; }\n}\n",
    );
    write(
        root,
        "src/main/java/com/acme/app/App.java",
        "package com.acme.app;\n\nimport com.acme.store.Store;\n\npublic class App {\n    void run() {\n        Store s = Store.open();\n        s.get(\"a\");\n    }\n}\n",
    );
    write(
        root,
        "src/test/java/com/acme/app/AppTest.java",
        "package com.acme.app;\n\nclass AppTest {\n    void runs() { new App().run(); }\n}\n",
    );
    let facts = graph(&load(root));
    let refs = rows(&facts, "ref");
    let expected = [
        "src/main/java/com/acme/app/App.java java:com/acme/store use src/main/java/com/acme/app/App.java 3",
        "src/main/java/com/acme/app/App.java#App.run src/main/java/com/acme/store/Store.java#Store.open call src/main/java/com/acme/app/App.java 7",
        "src/main/java/com/acme/app/App.java#App.run src/main/java/com/acme/store/Store.java#Store.get method src/main/java/com/acme/app/App.java 8",
        "src/test/java/com/acme/app/AppTest.java#AppTest.runs src/main/java/com/acme/app/App.java#App.run method src/test/java/com/acme/app/AppTest.java 4",
    ];
    for row in expected {
        assert!(refs.contains(&row.to_owned()), "{row} not in {refs:#?}");
    }
    let symbols = rows(&facts, "symbol");
    assert!(
        symbols
            .iter()
            .any(|s| s.starts_with("java:com/acme/app ") && s.ends_with(" package app")),
        "{symbols:#?}"
    );
}

#[test]
fn a_files_facts_name_its_symbols_as_the_projects_do() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "src/main/java/a/A.java",
        "package a;\n\nclass A extends B {\n    void f() { g(); }\n}\n",
    );
    write(
        root,
        "src/main/java/a/B.java",
        "package a;\n\nclass B {\n    void g() {}\n}\n",
    );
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
