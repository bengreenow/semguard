//! Proto for semguard, read with `tree-sitter-proto` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{
    C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit, slash_parent,
};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Proto, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Proto;

/// Proto's frontend.
pub type Frontend = Sitter<Proto>;

/// Proto's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("proto");

impl Units for Proto {
    const UNIT: &'static str = "module";
}

impl Grammar for Proto {
    const NAME: &'static str = "proto";
    const PREFIX: &'static str = "proto";
    const EXTENSIONS: &'static [&'static str] = &["proto"];
    const SKIPPED: &'static [&'static str] = &["node_modules", ".git", "vendor", "target"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/proto/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/proto/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = C_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_proto::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        slash_parent(written, &["proto"])
    }
}
