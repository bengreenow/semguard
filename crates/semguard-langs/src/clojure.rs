//! Clojure for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Clojure, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clojure;

/// Clojure's frontend.
pub type Frontend = Sitter<Clojure>;

/// Clojure's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("clojure");

/// Clojure comment markers.
pub const COMMENTS: Comments = Comments {
    line: &[";"],
    block: &[],
    doc: &[";;;"],
};

impl Units for Clojure {
    const UNIT: &'static str = "module";
}

impl Grammar for Clojure {
    const NAME: &'static str = "clojure";
    const PREFIX: &'static str = "clojure";
    const EXTENSIONS: &'static [&'static str] = &["clj", "cljs", "cljc", "edn"];
    const SKIPPED: &'static [&'static str] =
        &["target", ".cpcache", ".shadow-cljs", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/clojure/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/clojure/imports.scm");
    const SEPARATORS: &'static [&'static str] = &[".", "/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_clojure::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
