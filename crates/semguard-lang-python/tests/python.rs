//! Python summaries, resolution, and a file's facts against the project's.

use std::path::Path;

use semguard_cache::{FileCache, Inputs};
use semguard_graph::{FactValue, Graph, core_facts};
use semguard_lang::Project;
use semguard_lang::summary::{CommentKind, DeclKind, NameUse};
use semguard_lang_python::{Python as FRONTEND, summarize as python};

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn load(root: &Path) -> Project<FRONTEND> {
    semguard_lang::load(root, &FileCache::disabled(), &|_| false, &Inputs::new())
}

fn text(value: &FactValue) -> String {
    match value {
        FactValue::Str(text) => text.to_string(),
        FactValue::Int(n) => n.to_string(),
    }
}

/// `relation`'s rows, each as `a b c`, sorted.
fn rows(facts: &semguard_graph::FactSet, relation: &str) -> Vec<String> {
    let mut rows: Vec<String> = facts
        .get(relation)
        .iter()
        .map(|row| row.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect();
    rows.sort();
    rows
}

/// Every row of a file's core facts is the project's.
fn files_facts_are_the_projects(project: &Project<FRONTEND>) -> Vec<String> {
    let mut graph = Graph::new();
    project.resolve_into(&mut graph, semguard_lang::resolve::Replay::Never);
    let all = core_facts(&graph).facts;
    for source in &project.sources {
        let facts = source.facts();
        for relation in semguard_lang::facts::OF_A_FILE {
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
    rows(&all, "symbol")
}

fn refs(project: &Project<FRONTEND>) -> Vec<String> {
    let mut graph = Graph::new();
    project.resolve_into(&mut graph, semguard_lang::resolve::Replay::Never);
    rows(&core_facts(&graph).facts, "ref")
}

const SHOP: &str = r#""""Users."""
import os.path
from .models import User as U, Kind
from helpers import *

LIMIT: int = 10


@dataclass
class Store(Base, metaclass=Meta):
    """Keeps users."""

    kind = Kind.A

    def __init__(self, path: str, items=[]) -> None:
        self.path = path
        self.save()

    async def save(self, *args, **kw):
        try:
            if self.path:
                for item in args:
                    print(item.name, end="")
        except Exception:
            pass
        total = [u for u in self.users() if u]
        return os.path.join(total, LIMIT)

    def later(self):
        raise NotImplementedError


def main():
    # TODO: retry
    store = Store("x")
    store.save()
    assert U
"#;

#[test]
fn a_python_summary_has_its_declarations_and_patterns() {
    let summary = python::summarize(SHOP);
    let decls: Vec<(DeclKind, &str, Option<u32>)> = summary
        .decls
        .iter()
        .map(|d| (d.kind, d.name.as_str(), d.parent))
        .collect();
    assert_eq!(
        decls,
        [
            (DeclKind::Variable, "LIMIT", None),
            (DeclKind::Class, "Store", None),
            (DeclKind::Field, "kind", Some(1)),
            (DeclKind::Constructor, "__init__", Some(1)),
            (DeclKind::Method, "save", Some(1)),
            (DeclKind::Method, "later", Some(1)),
            (DeclKind::Function, "main", None),
        ]
    );
    assert_eq!(summary.decls[0].returns.as_deref(), Some("int"));
    assert_eq!(summary.decls[1].modifiers, ["@dataclass"]);
    let init = &summary.decls[3];
    let params: Vec<(&str, &str)> = init
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.ty.as_str()))
        .collect();
    assert_eq!(params, [("self", ""), ("path", "str"), ("items", "")]);
    assert_eq!(init.returns.as_deref(), Some("None"));
    let save = &summary.decls[4];
    assert_eq!(save.modifiers, ["async"]);
    assert_eq!(save.params[1].name, "*args");
    let imports: Vec<(String, Option<&str>, bool, u32)> = summary
        .imports
        .iter()
        .map(|i| (i.path.join("."), i.alias.as_deref(), i.is_static, i.level))
        .collect();
    assert_eq!(
        imports,
        [
            ("os.path".to_owned(), None, false, 0),
            ("models.User".to_owned(), Some("U"), false, 1),
            ("models.Kind".to_owned(), Some("Kind"), false, 1),
            ("helpers".to_owned(), None, true, 0),
        ]
    );
}

#[test]
fn a_python_summary_has_the_names_it_reads_and_its_comments() {
    let summary = python::summarize(SHOP);
    let named = |path: &[&str], kind: NameUse| {
        summary
            .refs
            .iter()
            .any(|r| r.path == path && r.kind == kind)
    };
    assert!(named(&["Base"], NameUse::Inherit), "{:?}", summary.refs);
    assert!(named(&["str"], NameUse::Type));
    assert!(named(&["self", "save"], NameUse::Call));
    assert!(named(&["self", "users"], NameUse::Call));
    assert!(named(&["os", "path", "join"], NameUse::Call));
    assert!(named(&["Store"], NameUse::Call));
    assert!(named(&["Kind", "A"], NameUse::Value));
    for local in ["item", "total", "u", "args", "path", "store"] {
        assert!(
            !summary.refs.iter().any(|r| r.path[0] == local),
            "`{local}` is a local: {:?}",
            summary.refs
        );
    }
    assert!(
        summary.calls.iter().any(|c| c.name == "save"),
        "store.save()"
    );
    let callees: Vec<&str> = summary.callees.iter().map(|c| c.callee.as_str()).collect();
    assert!(callees.contains(&"print") && callees.contains(&"os.path.join"));
    assert!(
        summary
            .arguments
            .iter()
            .any(|a| a.callee == "print" && a.label == "end")
    );
    let comments: Vec<(CommentKind, &str)> = summary
        .comments
        .iter()
        .map(|c| (c.kind, c.text.as_str()))
        .collect();
    assert_eq!(
        comments,
        [
            (CommentKind::Doc, "Users."),
            (CommentKind::Doc, "Keeps users."),
            (CommentKind::Line, "TODO: retry"),
        ]
    );
    assert_eq!(
        summary.comments[2].placement.code.as_deref(),
        Some("store = Store(\"x\")")
    );
    assert_eq!(summary.error, None);
}

#[test]
fn a_python_file_emits_full_ast_nodes_and_parent_edges() {
    let text = "def f(n):\n    try:\n        pass\n    except ValueError:\n        if n:\n            assert n\n";
    let facts = semguard_lang::file_facts::<semguard_lang_python::Python>("src/mod.py", text);
    let kinds: Vec<&str> = facts
        .get("py:node")
        .iter()
        .filter_map(|row| match &row[1] {
            semguard_graph::FactValue::Str(s) => Some(s.as_ref()),
            semguard_graph::FactValue::Int(_) => None,
        })
        .collect();
    assert!(kinds.contains(&"FunctionDef"), "{kinds:?}");
    assert!(kinds.contains(&"Try"), "{kinds:?}");
    assert!(kinds.contains(&"ExceptHandler"), "{kinds:?}");
    assert!(kinds.contains(&"If"), "{kinds:?}");
    assert!(kinds.contains(&"Assert"), "{kinds:?}");
    assert_ne!(facts.get("py:parent").len(), 0);
    assert!(facts.get("py:decl_node").len() >= 2);
}

#[test]
fn a_file_that_doesnt_parse_is_summarized_around_where_it_fails() {
    let summary = python::summarize("def ok():\n    pass\n\ndef broken(:\n    pass\n");
    assert_eq!(summary.error.as_deref(), Some("doesn't parse at line 4"));
    assert_eq!(summary.decls[0].name, "ok");
}

#[test]
fn a_files_facts_name_its_symbols_as_the_projects_do() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "app/__init__.py", "");
    write(
        root,
        "app/models.py",
        "class User:\n    def save(self): ...\n    def save(self, x): ...\n",
    );
    let symbols = files_facts_are_the_projects(&load(root));
    assert!(
        symbols.contains(&"app/models.py#User.save #2 method save".to_owned()),
        "{symbols:?}"
    );
}

#[test]
fn names_resolve_through_modules_imports_and_self() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "src/app/__init__.py", "");
    write(
        root,
        "src/app/models.py",
        "class User:\n    def save(self):\n        self.validate()\n    def validate(self): ...\n\ndef make():\n    return User()\n",
    );
    write(root, "src/app/api/__init__.py", "");
    write(
        root,
        "src/app/api/routes.py",
        "import os\nfrom ..models import User, make\nfrom app import models\nimport app.models as m\n\ndef create():\n    user = make()\n    user.save()\n    models.User()\n    m.make()\n    os.getcwd()\n\nclass Admin(User):\n    pass\n",
    );
    let refs = refs(&load(root));
    let expected = [
        "src/app/models.py#User.save src/app/models.py#User.validate call src/app/models.py 3",
        "src/app/models.py#make src/app/models.py#User call src/app/models.py 7",
        "src/app/api/routes.py src/app/models.py use src/app/api/routes.py 2",
        "src/app/api/routes.py#create src/app/models.py#make call src/app/api/routes.py 7",
        "src/app/api/routes.py#create src/app/models.py#User.save method src/app/api/routes.py 8",
        "src/app/api/routes.py#create src/app/models.py#User call src/app/api/routes.py 9",
        "src/app/api/routes.py#create src/app/models.py#make call src/app/api/routes.py 10",
        "src/app/api/routes.py#create os.getcwd call src/app/api/routes.py 11",
        "src/app/api/routes.py#Admin src/app/models.py#User impl src/app/api/routes.py 13",
    ];
    for row in expected {
        assert!(refs.contains(&row.to_owned()), "{row} not in {refs:#?}");
    }
}

#[test]
fn a_python_file_is_a_module_and_two_that_import_each_other_are_a_cycle() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "src/app/__init__.py", "");
    write(
        root,
        "src/app/orders.py",
        "from .prices import total\n\ndef place():\n    return total()\n",
    );
    write(
        root,
        "src/app/prices.py",
        "from .orders import place\n\ndef total():\n    return place()\n",
    );
    let mut graph = Graph::new();
    load(root).resolve_into(&mut graph, semguard_lang::resolve::Replay::Never);
    let facts = core_facts(&graph).facts;
    let symbols = rows(&facts, "symbol");
    assert!(
        symbols.contains(&"src/app/orders.py module orders.py".to_owned()),
        "{symbols:?}"
    );
    assert_eq!(rows(&facts, "scc"), ["py:src 0 2"]);
    assert_eq!(
        rows(&facts, "scc_member"),
        ["0 src/app/orders.py", "0 src/app/prices.py"]
    );
}

#[test]
fn a_name_resolves_through_what_a_package_re_exports() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "src/app/__init__.py",
        "from ._client import Client\nfrom ._models import *\n",
    );
    write(
        root,
        "src/app/_client.py",
        "class Client:\n    def send(self): ...\n",
    );
    write(root, "src/app/_models.py", "class Request: ...\n");
    write(
        root,
        "src/main.py",
        "import app\nfrom app import Client, Request\n\ndef run():\n    Client().send()\n    Request()\n    app.Client.send\n",
    );
    let refs = refs(&load(root));
    for expected in [
        "src/main.py#run src/app/_client.py#Client call src/main.py 5",
        "src/main.py#run src/app/_models.py#Request call src/main.py 6",
        "src/main.py#run src/app/_client.py#Client.send value src/main.py 7",
    ] {
        assert!(refs.contains(&expected.to_owned()), "{expected}\n{refs:#?}");
    }
}
