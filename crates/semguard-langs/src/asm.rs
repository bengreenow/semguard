//! Assembly for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Assembly, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asm;

/// Assembly's frontend.
pub type Frontend = Sitter<Asm>;

/// Assembly's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("asm");

/// Assembly comment markers.
pub const COMMENTS: Comments = Comments {
    line: &[";", "#", "//"],
    block: &[("/*", "*/")],
    doc: &[";;;"],
};

impl Units for Asm {
    const UNIT: &'static str = "module";
}

impl Grammar for Asm {
    const NAME: &'static str = "asm";
    const PREFIX: &'static str = "asm";
    const EXTENSIONS: &'static [&'static str] = &["s", "S", "asm"];
    const SKIPPED: &'static [&'static str] = &["build", "out", "dist", "target", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/asm/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/asm/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["line_comment", "block_comment"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_asm::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
