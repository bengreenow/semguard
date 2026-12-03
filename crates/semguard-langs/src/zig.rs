//! Zig for semguard, read with `tree-sitter-zig` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Zig, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Zig;

/// Zig's frontend.
pub type Frontend = Sitter<Zig>;

/// Zig's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("zig");

/// Zig comments: `//`, with `///` and `//!` for doc comments.
pub const ZIG_COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[],
    doc: &["///", "//!"],
};

impl Units for Zig {
    const UNIT: &'static str = "module";
}

impl Grammar for Zig {
    const NAME: &'static str = "zig";
    const PREFIX: &'static str = "zig";
    const EXTENSIONS: &'static [&'static str] = &["zig"];
    const SKIPPED: &'static [&'static str] = &["zig-out", ".zig-cache", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/zig/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/zig/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/", "."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = ZIG_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_zig::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        slash_parent(written, &["zig"])
    }
}
