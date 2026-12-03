//! Odin for semguard, read with `tree-sitter-odin` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{
    C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit, slash_parent,
};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Odin, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Odin;

/// Odin's frontend.
pub type Frontend = Sitter<Odin>;

/// Odin's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("odin");

impl Units for Odin {
    const UNIT: &'static str = "module";
}

impl Grammar for Odin {
    const NAME: &'static str = "odin";
    const PREFIX: &'static str = "odin";
    const EXTENSIONS: &'static [&'static str] = &["odin"];
    const SKIPPED: &'static [&'static str] = &[".git", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/odin/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/odin/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment", "block_comment"];
    const COMMENTS: Comments = C_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_odin::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        slash_parent(written, &["odin"])
    }
}
