//! Go for anvil, read with tree-sitter-go (RFD0016).
//!
//! Each file is summarized from its text alone, with the queries in `queries/`. Its unit
//! is its package: its directory, as Go has it. A name is looked up in its package, then
//! in the packages its file imports: an import names the project's package whose
//! directory its path ends with (`app/internal/store` is `internal/store`), and
//! `store.Get` is `Get` of the package the file imports as `store`. A method is its
//! receiver's, wherever in the package that type is declared.

use anvil_graph::Relation;
use anvil_lang::grammar::{C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit};
use anvil_lang::units::Units;
use anvil_lang::{Place, grammar_queries, syntax_relations};

/// Go, as anvil reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Go;

/// Go's frontend.
pub type Frontend = Sitter<Go>;

/// Go's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = syntax_relations!("go");

/// The kinds of `go:syntax`: what `queries/sites.scm` captures.
pub const SITES: &[&str] = &[
    "generated",
    "package_main",
    "panic",
    "print",
    "exit",
    "empty_error_check",
    "context_todo",
    "sleep",
    "empty_interface",
];

/// A Go package is a directory: its files see one another's declarations.
impl Units for Go {
    const UNIT: &'static str = "package";
}

impl Grammar for Go {
    const NAME: &'static str = "go";
    const PREFIX: &'static str = "go";
    const EXTENSIONS: &'static [&'static str] = &["go"];
    const SKIPPED: &'static [&'static str] = &["vendor", "testdata", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const SITES: &'static [&'static str] = SITES;
    const VERSION: u32 = 3;

    const TAGS: &'static str = include_str!("../queries/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/imports.scm");
    const SITES_QUERY: &'static str = include_str!("../queries/sites.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = C_COMMENTS;
    const NESTS: &'static [&'static str] = &[
        "if_statement",
        "for_statement",
        "expression_switch_statement",
        "type_switch_statement",
        "select_statement",
    ];

    fn language() -> tree_sitter::Language {
        tree_sitter_go::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }
}

#[cfg(test)]
mod tests {
    use anvil_lang::Place;
    use anvil_lang::grammar::Grammar;

    use super::Go;

    #[test]
    fn a_go_file_is_its_directorys_package() {
        let unit = |path| Go::unit(path, &[], "repo");
        assert_eq!(
            unit("internal/store/store.go"),
            Place::new("internal/store", "store")
        );
        assert_eq!(unit("cmd/app/main.go"), Place::new("cmd/app", "app"));
        assert_eq!(unit("main.go"), Place::new(".", "repo"));
    }
}
