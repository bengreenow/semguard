//! Toml for semguard, read with `tree-sitter-toml-ng` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, HASH_COMMENTS, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Toml, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Toml;

/// Toml's frontend.
pub type Frontend = Sitter<Toml>;

/// Toml's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("toml");

impl Units for Toml {
    const UNIT: &'static str = "module";
}

impl Grammar for Toml {
    const NAME: &'static str = "toml";
    const PREFIX: &'static str = "toml";
    const EXTENSIONS: &'static [&'static str] = &["toml"];
    const SKIPPED: &'static [&'static str] = &[".git", "target", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 2;

    const TAGS: &'static str = include_str!("../queries/toml/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/toml/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    /// A dotted key's text, `a.b.c`: a rule compares keys by what's written.
    const WHOLE_TEXT: &'static [&'static str] = &["dotted_key"];
    const COMMENTS: Comments = HASH_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_toml_ng::LANGUAGE.into()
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
