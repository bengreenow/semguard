//! C for semguard, read with `tree-sitter-c` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// C, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct C;

/// C's frontend.
pub type Frontend = Sitter<C>;

/// C's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("c");

/// C comments: `//`, `/* ... */`, with `/**` and `///` for doc comments.
pub const C_COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/")],
    doc: &["/**", "/*!", "///"],
};

impl Units for C {
    const UNIT: &'static str = "module";
}

impl Grammar for C {
    const NAME: &'static str = "c";
    const PREFIX: &'static str = "c";
    const EXTENSIONS: &'static [&'static str] = &["c", "h"];
    const SKIPPED: &'static [&'static str] = &[
        "build",
        "cmake-build-debug",
        "cmake-build-release",
        "out",
        "dist",
        "node_modules",
        ".git",
    ];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/c/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/c/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = C_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_c::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        let stripped = written.trim_matches(|c| c == '"' || c == '<' || c == '>');
        slash_parent(stripped, &["h", "c"])
    }
}
