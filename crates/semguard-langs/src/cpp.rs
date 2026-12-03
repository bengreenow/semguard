//! C++ for semguard, read with `tree-sitter-cpp` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// C++, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cpp;

/// C++'s frontend.
pub type Frontend = Sitter<Cpp>;

/// C++'s syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("cpp");

/// C++ comments: `//`, `/* ... */`, with `/**` and `///` for doc comments.
pub const CPP_COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/")],
    doc: &["/**", "/*!", "///"],
};

impl Units for Cpp {
    const UNIT: &'static str = "module";
}

impl Grammar for Cpp {
    const NAME: &'static str = "cpp";
    const PREFIX: &'static str = "cpp";
    const EXTENSIONS: &'static [&'static str] = &["cpp", "cc", "cxx", "hpp", "hh", "hxx"];
    const SKIPPED: &'static [&'static str] = &[
        "build",
        "cmake-build-debug",
        "cmake-build-release",
        "out",
        "dist",
        "node_modules",
        ".git",
    ];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/cpp/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/cpp/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["::", "/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = CPP_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_cpp::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        let stripped = written.trim_matches(|c| c == '"' || c == '<' || c == '>');
        slash_parent(stripped, &["hpp", "hh", "hxx", "h", "cpp", "cc", "cxx"])
    }
}
