//! The project the CLI's tests check, and reading what `semguard` prints.

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::Value;

pub fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write(
        root,
        "semguard.toml",
        "[rules]\nwarn = [\"env-chokepoint\"]\n",
    );
    write(
        root,
        "src/lib.rs",
        "mod a;\nmod b;\nmod config;\n\npub fn port() -> String {\n    std::env::var(\"PORT\").unwrap_or_default()\n}\n",
    );
    write(root, "src/a.rs", "pub fn f() {\n    crate::b::g();\n}\n");
    write(root, "src/b.rs", "pub fn g() {\n    crate::a::f();\n}\n");
    write(
        root,
        "src/config.rs",
        "pub fn load() -> Option<String> {\n    std::env::var(\"X\").ok()\n}\n",
    );
    write(
        root,
        ".semguard/rules/no-module-cycles.dl",
        "% Modules must not depend on each other in a cycle.\nscc(Parent, Scc, _), scc_member(Scc, Module), symbol(Module, module, _), defined_at(Module, File, Line)\n",
    );
    write(
        root,
        ".semguard/rules/env-chokepoint.dl",
        "% Only `config` reads the environment.\nref(From, To, _, File, Line), startsWith(To, \"std::env::var\"), !within(From, \"demo::config\")\n",
    );
    tmp
}

pub fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|err| {
        panic!(
            "{err}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}
