//! Go for semguard, read with tree-sitter-go (RFD0016).
//!
//! Each file is summarized from its text alone, with the queries in `queries/`. Its unit
//! is its package: its directory, as Go has it. A name is looked up in its package, then
//! in the packages its file imports: an import names the project's package whose
//! directory its path ends with (`app/internal/store` is `internal/store`), and
//! `store.Get` is `Get` of the package the file imports as `store`. A method is its
//! receiver's, wherever in the package that type is declared.

use semguard_graph::Relation;
use semguard_lang::grammar::{C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Go, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Go;

/// Go's frontend.
pub type Frontend = Sitter<Go>;

/// Go's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("go");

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
    const VERSION: u32 = 11;

    const TAGS: &'static str = include_str!("../queries/go/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/go/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = C_COMMENTS;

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
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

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
