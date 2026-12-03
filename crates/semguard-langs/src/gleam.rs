//! Gleam for semguard, read with `tree-sitter-gleam` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Gleam, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Gleam;

/// Gleam's frontend.
pub type Frontend = Sitter<Gleam>;

/// Gleam's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("gleam");

/// Gleam comments: `//`, with `///` and `////` for doc comments.
pub const GLEAM_COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[],
    doc: &["////", "///"],
};

impl Units for Gleam {
    const UNIT: &'static str = "module";
}

impl Grammar for Gleam {
    const NAME: &'static str = "gleam";
    const PREFIX: &'static str = "gleam";
    const EXTENSIONS: &'static [&'static str] = &["gleam"];
    const SKIPPED: &'static [&'static str] = &["build", ".git", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/gleam/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/gleam/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] =
        &["comment", "module_comment", "statement_comment"];
    const COMMENTS: Comments = GLEAM_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_gleam::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        slash_parent(written, &["gleam"])
    }
}
