//! Rescript for semguard, read with `arborium-rescript` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{
    C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit, dotted_parent,
};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Rescript, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rescript;

/// Rescript's frontend.
pub type Frontend = Sitter<Rescript>;

/// Rescript's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("rescript");

impl Units for Rescript {
    const UNIT: &'static str = "module";
}

impl Grammar for Rescript {
    const NAME: &'static str = "rescript";
    const PREFIX: &'static str = "rescript";
    const EXTENSIONS: &'static [&'static str] = &["res", "resi"];
    const SKIPPED: &'static [&'static str] = &["lib", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/rescript/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/rescript/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = C_COMMENTS;

    fn language() -> tree_sitter::Language {
        arborium_rescript::language().into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        dotted_parent(written)
    }
}
