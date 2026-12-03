//! D for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// D, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct D;

/// D's frontend.
pub type Frontend = Sitter<D>;

/// D's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("d");

/// D comment markers.
pub const COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/"), ("/+", "+/")],
    doc: &["///", "/**", "/++"],
};

impl Units for D {
    const UNIT: &'static str = "module";
}

impl Grammar for D {
    const NAME: &'static str = "d";
    const PREFIX: &'static str = "d";
    const EXTENSIONS: &'static [&'static str] = &["d", "di"];
    const SKIPPED: &'static [&'static str] = &[".dub", "build", "out", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/d/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/d/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_d::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
