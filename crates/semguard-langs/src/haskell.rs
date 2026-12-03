//! Haskell for semguard, read with tree-sitter-haskell (RFD0016).
//!
//! Each `.hs` file is summarized from its text alone, with the queries in `queries/`. Its
//! unit is its module path under `src`, `app`, `lib`, or `test` (or its directory). An
//! `import` declaration resolves qualified and unqualified references across modules.

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, dotted_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Haskell, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Haskell;

/// Haskell's frontend.
pub type Frontend = Sitter<Haskell>;

/// Haskell's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("haskell");

/// Haskell comments: `--` and `{- -}`, with `-- |`, `-- ^`, and `{-|` for Haddock docs.
pub const HASKELL_COMMENTS: Comments = Comments {
    line: &["--"],
    block: &[("{-", "-}")],
    doc: &["-- |", "-- ^", "{-|"],
};

/// A Haskell directory/module unit.
impl Units for Haskell {
    const UNIT: &'static str = "module";
}

impl Grammar for Haskell {
    const NAME: &'static str = "haskell";
    const PREFIX: &'static str = "haskell";
    const EXTENSIONS: &'static [&'static str] = &["hs"];
    const SKIPPED: &'static [&'static str] =
        &["dist-newstyle", ".stack-work", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/haskell/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/haskell/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment", "haddock"];
    const COMMENTS: Comments = HASKELL_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_haskell::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        module_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        dotted_parent(written)
    }
}

/// The package directory of a Haskell file: its directory under `src`, `app`, `lib`, or
/// `test` (or its directory otherwise).
fn module_unit(path: &str, root_name: &str) -> Place {
    let dirs: Vec<&str> = path.split('/').collect();
    let dirs = &dirs[..dirs.len().saturating_sub(1)];
    if let Some((&first, rest)) = dirs.split_first()
        && matches!(first, "src" | "app" | "lib" | "test" | "tests")
    {
        return match rest {
            [] => Place::new(".", root_name),
            pkg => Place::new(pkg.join("/"), *pkg.last().unwrap_or(&root_name)),
        };
    }
    directory_unit(path, root_name)
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

    use super::{Haskell, module_unit};

    #[test]
    fn a_haskell_file_is_its_directory_under_src() {
        let unit = |path| module_unit(path, "repo");
        assert_eq!(unit("src/Shop/Order.hs"), Place::new("Shop", "Shop"));
        assert_eq!(unit("src/Main.hs"), Place::new(".", "repo"));
        assert_eq!(unit("Order.hs"), Place::new(".", "repo"));
    }

    #[test]
    fn import_names_its_parent_directory() {
        assert_eq!(
            Haskell::import_path("Shop.Pricing.Prices"),
            ["Shop", "Pricing"]
        );
        assert_eq!(Haskell::import_path("Prices"), ["Prices"]);
    }
}
