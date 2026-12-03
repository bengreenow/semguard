//! Objective-C for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Objective-C, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Objc;

/// Objective-C's frontend.
pub type Frontend = Sitter<Objc>;

/// Objective-C's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("objc");

/// Objective-C comment markers.
pub const COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/")],
    doc: &["/**", "///"],
};

impl Units for Objc {
    const UNIT: &'static str = "module";
}

impl Grammar for Objc {
    const NAME: &'static str = "objc";
    const PREFIX: &'static str = "objc";
    const EXTENSIONS: &'static [&'static str] = &["m", "mm"];
    const SKIPPED: &'static [&'static str] = &["build", "DerivedData", "Pods", "Carthage", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/objc/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/objc/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_objc::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
