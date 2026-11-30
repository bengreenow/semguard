//! Replaying what the last check resolved (RFD0020) finds what resolving everything finds:
//! after a body edit, a line added above a declaration, a new function another file calls,
//! a function removed while a call still names it, and a re-export changed.

use std::path::Path;

use anvil_cache::{FileCache, Inputs};
use anvil_graph::{FactValue, Graph, core_facts};
use anvil_lang::resolve::{Replay, Resolutions};
use anvil_lang_python::Python;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn text(value: &FactValue) -> String {
    match value {
        FactValue::Str(text) => text.to_string(),
        FactValue::Int(n) => n.to_string(),
    }
}

/// Every core fact of `graph`, each as `relation a b c`, sorted.
fn facts(graph: &Graph) -> Vec<String> {
    let facts = core_facts(graph).facts;
    let mut rows: Vec<String> = facts
        .relations()
        .flat_map(|(relation, rows)| {
            rows.iter().map(move |row| {
                let row: Vec<String> = row.iter().map(text).collect();
                format!("{relation} {}", row.join(" "))
            })
        })
        .collect();
    rows.sort();
    rows
}

/// The project's facts, resolved as `replay` says, and what it found.
fn resolve(root: &Path, replay: Replay<'_>) -> (Vec<String>, Option<Resolutions>) {
    let project =
        anvil_lang::load::<Python>(root, &FileCache::disabled(), &|_| false, &Inputs::new());
    let mut graph = Graph::new();
    let found = project.resolve_into(&mut graph, replay);
    (facts(&graph), found)
}

#[test]
fn a_replayed_resolution_is_what_resolving_everything_finds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "pyproject.toml", "[project]\nname = \"shop\"\n");
    write(root, "shop/__init__.py", "from .models import User\n");
    write(
        root,
        "shop/models.py",
        "class User:\n    def save(self):\n        return helper()\n\ndef helper():\n    return 1\n",
    );
    write(
        root,
        "shop/views.py",
        "from shop import User\nfrom .models import *\n\ndef view():\n    User().save()\n    return helper()\n",
    );
    write(
        root,
        "app.py",
        "import os\nimport shop\nfrom shop.views import view\n\nshop.User\nview()\nos.path.join(\"a\", \"b\")\n",
    );

    let (found, last) = resolve(root, Replay::From(None));
    assert_eq!(found, resolve(root, Replay::Never).0);
    let mut last = last.unwrap();
    assert_eq!(last.replayed(), 0);

    let edits: [(&str, &str, &str, usize); 5] = [
        (
            "a body edit",
            "shop/views.py",
            "from shop import User\nfrom .models import *\n\ndef view():\n    User().save()\n    helper()\n    return helper()\n",
            3,
        ),
        (
            "a line above every declaration",
            "shop/models.py",
            "\"\"\"Models.\"\"\"\nclass User:\n    def save(self):\n        return helper()\n\ndef helper():\n    return 1\n",
            3,
        ),
        (
            "a new function another file calls",
            "shop/models.py",
            "\"\"\"Models.\"\"\"\nclass User:\n    def save(self):\n        return helper()\n\ndef helper():\n    return extra()\n\ndef extra():\n    return 2\n",
            0,
        ),
        (
            "a function removed while a call names it",
            "shop/models.py",
            "\"\"\"Models.\"\"\"\nclass User:\n    def save(self):\n        return helper()\n\ndef extra():\n    return 2\n",
            0,
        ),
        (
            "a re-export changed",
            "shop/__init__.py",
            "from .models import extra as User\n",
            0,
        ),
    ];
    for (edit, path, text, replayed) in edits {
        write(root, path, text);
        let (found, next) = resolve(root, Replay::From(Some(&last)));
        assert_eq!(found, resolve(root, Replay::Never).0, "after {edit}");
        let next = next.unwrap();
        assert_eq!(next.replayed(), replayed, "files replayed after {edit}");
        last = next;
    }
}
