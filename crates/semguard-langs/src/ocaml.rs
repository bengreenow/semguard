//! OCaml for semguard, read with tree-sitter-ocaml (RFD0016).
//!
//! Each `.ml` file is summarized from its text alone, with the queries in `queries/`. Its
//! unit is its directory (matching dune libraries). `open` and `include` declarations
//! resolve modules across directories.

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// OCaml, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ocaml;

/// OCaml's frontend.
pub type Frontend = Sitter<Ocaml>;

/// OCaml's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("ocaml");

/// OCaml comments: `(* ... *)`, with `(** ... *)` for odoc comments.
pub const OCAML_COMMENTS: Comments = Comments {
    line: &[],
    block: &[("(*", "*)")],
    doc: &["(**"],
};

/// An OCaml library directory unit: its modules see one another's declarations.
impl Units for Ocaml {
    const UNIT: &'static str = "module";
}

impl Grammar for Ocaml {
    const NAME: &'static str = "ocaml";
    const PREFIX: &'static str = "ocaml";
    const EXTENSIONS: &'static [&'static str] = &["ml"];
    const SKIPPED: &'static [&'static str] = &["_build", "_opam", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/ocaml/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/ocaml/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = OCAML_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_ocaml::LANGUAGE_OCAML.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        opened_module(written)
    }
}

/// The module path an OCaml `open` or `include` names: `Shop.Pricing` -> `["shop", "pricing"]`.
fn opened_module(written: &str) -> Vec<String> {
    written
        .trim()
        .split('.')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

    use super::{Ocaml, opened_module};

    #[test]
    fn an_ocaml_file_is_its_directorys_module() {
        let unit = |path| Ocaml::unit(path, &[], "app");
        assert_eq!(unit("lib/shop/order.ml"), Place::new("lib/shop", "shop"));
        assert_eq!(unit("main.ml"), Place::new(".", "app"));
    }

    #[test]
    fn open_names_its_module_path() {
        assert_eq!(opened_module("Shop.Pricing"), ["shop", "pricing"]);
        assert_eq!(opened_module("Prices"), ["prices"]);
    }
}
