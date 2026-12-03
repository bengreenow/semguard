//! Yaml for semguard, read with `tree-sitter-yaml` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, HASH_COMMENTS, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Yaml, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Yaml;

/// Yaml's frontend.
pub type Frontend = Sitter<Yaml>;

/// Yaml's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("yaml");

impl Units for Yaml {
    const UNIT: &'static str = "module";
}

impl Grammar for Yaml {
    const NAME: &'static str = "yaml";
    const PREFIX: &'static str = "yaml";
    const EXTENSIONS: &'static [&'static str] = &["yaml", "yml"];
    const SKIPPED: &'static [&'static str] = &[".git", "node_modules", "target"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/yaml/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/yaml/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = HASH_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_yaml::LANGUAGE.into()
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
