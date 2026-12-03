//! Julia for semguard, read with `tree-sitter-julia` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, dotted_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Julia, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Julia;

/// Julia's frontend.
pub type Frontend = Sitter<Julia>;

/// Julia's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("julia");

/// Julia comments: `#` and `#= =#`.
pub const JULIA_COMMENTS: Comments = Comments {
    line: &["#"],
    block: &[("#=", "=#")],
    doc: &[],
};

impl Units for Julia {
    const UNIT: &'static str = "module";
}

impl Grammar for Julia {
    const NAME: &'static str = "julia";
    const PREFIX: &'static str = "julia";
    const EXTENSIONS: &'static [&'static str] = &["jl"];
    const SKIPPED: &'static [&'static str] = &[".git", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/julia/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/julia/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["line_comment", "block_comment"];
    const COMMENTS: Comments = JULIA_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_julia::LANGUAGE.into()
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
