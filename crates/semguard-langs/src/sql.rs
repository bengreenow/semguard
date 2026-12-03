//! Sql for semguard, read with `tree-sitter-sequel` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, dotted_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Sql, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sql;

/// Sql's frontend.
pub type Frontend = Sitter<Sql>;

/// Sql's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("sql");

/// SQL comments: `--` and `/* */`.
pub const SQL_COMMENTS: Comments = Comments {
    line: &["--"],
    block: &[("/*", "*/")],
    doc: &["/**"],
};

impl Units for Sql {
    const UNIT: &'static str = "module";
}

impl Grammar for Sql {
    const NAME: &'static str = "sql";
    const PREFIX: &'static str = "sql";
    const EXTENSIONS: &'static [&'static str] = &["sql"];
    const SKIPPED: &'static [&'static str] = &[".git", "node_modules", "target"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/sql/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/sql/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment", "marginalia"];
    const COMMENTS: Comments = SQL_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_sequel::LANGUAGE.into()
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
