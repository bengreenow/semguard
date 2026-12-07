//! Json for semguard, read with `tree-sitter-json` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Json, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Json;

/// Json's frontend.
pub type Frontend = Sitter<Json>;

/// Json's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("json");

/// JSONC uses the JSON grammar's line and block comment nodes.
const JSONC_COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/")],
    doc: &[],
};

impl Units for Json {
    const UNIT: &'static str = "module";
}

impl Grammar for Json {
    const NAME: &'static str = "json";
    const PREFIX: &'static str = "json";
    const EXTENSIONS: &'static [&'static str] = &["json", "jsonc"];
    const SKIPPED: &'static [&'static str] = &[".git", "node_modules", "target", ".next", "dist"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 2;

    const TAGS: &'static str = include_str!("../queries/json/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/json/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = JSONC_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_json::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(_written: &str) -> Vec<String> {
        Vec::new()
    }
}
