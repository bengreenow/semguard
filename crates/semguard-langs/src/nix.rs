//! Nix for semguard, read with `tree-sitter-nix` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Nix, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nix;

/// Nix's frontend.
pub type Frontend = Sitter<Nix>;

/// Nix's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("nix");

/// Nix comments: `#` and `/* */`.
pub const NIX_COMMENTS: Comments = Comments {
    line: &["#"],
    block: &[("/*", "*/")],
    doc: &["/**"],
};

impl Units for Nix {
    const UNIT: &'static str = "module";
}

impl Grammar for Nix {
    const NAME: &'static str = "nix";
    const PREFIX: &'static str = "nix";
    const EXTENSIONS: &'static [&'static str] = &["nix"];
    const SKIPPED: &'static [&'static str] = &[".git", "result", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/nix/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/nix/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = NIX_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_nix::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        slash_parent(written, &["nix"])
    }
}
