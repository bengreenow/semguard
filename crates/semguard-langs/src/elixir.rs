//! Elixir for semguard, read with tree-sitter-elixir (RFD0016).
//!
//! Each `.ex`/`.exs` file is summarized from its text alone, with the queries in
//! `queries/`. Its unit is its directory. `alias`, `import`, `require`, and `use` calls
//! resolve modules across directories.

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, HASH_COMMENTS, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Elixir, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Elixir;

/// Elixir's frontend.
pub type Frontend = Sitter<Elixir>;

/// Elixir's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("elixir");

/// An Elixir directory unit: its modules see one another's declarations.
impl Units for Elixir {
    const UNIT: &'static str = "module";
}

impl Grammar for Elixir {
    const NAME: &'static str = "elixir";
    const PREFIX: &'static str = "elixir";
    const EXTENSIONS: &'static [&'static str] = &["ex", "exs"];
    const SKIPPED: &'static [&'static str] =
        &["_build", "deps", ".elixir_ls", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/elixir/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/elixir/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = HASH_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_elixir::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        aliased_module(written)
    }
}

/// The directory path an Elixir `alias`/`import`/`use` names:
/// `Shop.Pricing.Prices` -> `["shop", "pricing"]` (`snake_case` directory convention).
fn aliased_module(written: &str) -> Vec<String> {
    let mut parts: Vec<String> = written
        .trim()
        .split('.')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(to_snake_case)
        .collect();
    if parts.len() > 1 {
        parts.pop();
    }
    parts
}

fn to_snake_case(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len() + 4);
    for (idx, ch) in segment.chars().enumerate() {
        if ch.is_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            for low in ch.to_lowercase() {
                out.push(low);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

    use super::{Elixir, aliased_module};

    #[test]
    fn an_elixir_file_is_its_directorys_module() {
        let unit = |path| Elixir::unit(path, &[], "app");
        assert_eq!(unit("lib/shop/order.ex"), Place::new("lib/shop", "shop"));
        assert_eq!(unit("mix.exs"), Place::new(".", "app"));
    }

    #[test]
    fn alias_names_its_directory() {
        assert_eq!(aliased_module("App.Pricing.Prices"), ["app", "pricing"]);
        assert_eq!(aliased_module("OrderItem"), ["order_item"]);
    }
}
