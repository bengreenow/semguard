//! F# for semguard, read with tree-sitter (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// F#, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct FSharp;

/// F#'s frontend.
pub type Frontend = Sitter<FSharp>;

/// F#'s syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("fsharp");

/// F# comment markers.
pub const COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("(*", "*)")],
    doc: &["///"],
};

impl Units for FSharp {
    const UNIT: &'static str = "module";
}

impl Grammar for FSharp {
    const NAME: &'static str = "fsharp";
    const PREFIX: &'static str = "fsharp";
    const EXTENSIONS: &'static [&'static str] = &["fs", "fsi", "fsx"];
    const SKIPPED: &'static [&'static str] = &["bin", "obj", ".paket", "packages", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/fsharp/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/fsharp/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["line_comment", "block_comment"];
    const COMMENTS: Comments = COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_fsharp::LANGUAGE_FSHARP.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}
