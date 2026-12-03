//! Makefile for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Makefile, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Make;

/// Makefile's frontend.
pub type Frontend = Sitter<Make>;

/// Makefile's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("make");

/// Makefile comment markers.
pub const COMMENTS: Comments = Comments {
    line: &["#"],
    block: &[],
    doc: &["##"],
};

impl Units for Make {
    const UNIT: &'static str = "module";
}

impl Grammar for Make {
    const NAME: &'static str = "make";
    const PREFIX: &'static str = "make";
    const EXTENSIONS: &'static [&'static str] = &["mk"];
    const FILENAMES: &'static [&'static str] = &["Makefile", "GNUmakefile", "makefile"];
    const SKIPPED: &'static [&'static str] = &["build", "dist", "target", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 2;

    const TAGS: &'static str = include_str!("../queries/make/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/make/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const WHOLE_TEXT: &'static [&'static str] = &["recipe_line"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_make::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
