//! Prolog for semguard, read with `tree-sitter-prolog` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Prolog, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Prolog;

/// Prolog's frontend.
pub type Frontend = Sitter<Prolog>;

/// Prolog's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("prolog");

/// Prolog comments: `%` and `/* */`.
pub const PROLOG_COMMENTS: Comments = Comments {
    line: &["%"],
    block: &[("/*", "*/")],
    doc: &["%%", "/**"],
};

impl Units for Prolog {
    const UNIT: &'static str = "module";
}

impl Grammar for Prolog {
    const NAME: &'static str = "prolog";
    const PREFIX: &'static str = "prolog";
    const EXTENSIONS: &'static [&'static str] = &["pl", "pro"];
    const SKIPPED: &'static [&'static str] = &[".git", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/prolog/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/prolog/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["line_comment", "block_comment"];
    const COMMENTS: Comments = PROLOG_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_prolog::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        slash_parent(written, &["pl", "pro"])
    }
}
