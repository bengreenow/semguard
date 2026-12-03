//! Erlang for semguard, read with tree-sitter-erlang (RFD0016).
//!
//! Each `.erl`/`.hrl` file is summarized from its text alone, with the queries in
//! `queries/`. Its unit is its directory. `-import(...)` and `-include(...)` directives
//! resolve names across directories.

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Erlang, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Erlang;

/// Erlang's frontend.
pub type Frontend = Sitter<Erlang>;

/// Erlang's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("erlang");

/// Erlang comments: `%`, with `%%` and `%%%` for `EDoc` comments.
pub const ERLANG_COMMENTS: Comments = Comments {
    line: &["%"],
    block: &[],
    doc: &["%%%", "%%"],
};

/// An Erlang directory unit: its modules see one another's declarations.
impl Units for Erlang {
    const UNIT: &'static str = "module";
}

impl Grammar for Erlang {
    const NAME: &'static str = "erlang";
    const PREFIX: &'static str = "erlang";
    const EXTENSIONS: &'static [&'static str] = &["erl", "hrl"];
    const SKIPPED: &'static [&'static str] = &["_build", "ebin", "deps", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/erlang/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/erlang/imports.scm");
    const SEPARATORS: &'static [&'static str] = &[":", "/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = ERLANG_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_erlang::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        imported_module(written)
    }
}

/// The module or directory an Erlang `-import` or `-include` names.
fn imported_module(written: &str) -> Vec<String> {
    let cleaned = written.trim().trim_matches(|c| matches!(c, '\'' | '"'));
    let mut parts: Vec<String> = cleaned
        .split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .map(str::to_owned)
        .collect();
    if parts.last().is_some_and(|last| {
        std::path::Path::new(last)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("hrl") || ext.eq_ignore_ascii_case("erl"))
    }) {
        parts.pop();
    }
    parts
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

    use super::{Erlang, imported_module};

    #[test]
    fn an_erlang_file_is_its_directorys_module() {
        let unit = |path| Erlang::unit(path, &[], "app");
        assert_eq!(unit("src/shop/order.erl"), Place::new("src/shop", "shop"));
        assert_eq!(unit("order.erl"), Place::new(".", "app"));
    }

    #[test]
    fn import_and_include_name_their_target() {
        assert_eq!(imported_module("prices"), ["prices"]);
        assert_eq!(imported_module("\"include/shop.hrl\""), ["include"]);
    }
}
