//! Dart for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Dart, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Dart;

/// Dart's frontend.
pub type Frontend = Sitter<Dart>;

/// Dart's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("dart");

/// Dart comment markers.
pub const COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/")],
    doc: &["///", "/**"],
};

impl Units for Dart {
    const UNIT: &'static str = "module";
}

impl Grammar for Dart {
    const NAME: &'static str = "dart";
    const PREFIX: &'static str = "dart";
    const EXTENSIONS: &'static [&'static str] = &["dart"];
    const SKIPPED: &'static [&'static str] =
        &[".dart_tool", "build", ".pub-cache", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/dart/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/dart/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/", ":"];
    const COMMENT_NODES: &'static [&'static str] = &["comment", "documentation_comment"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        arborium_dart::language().into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
