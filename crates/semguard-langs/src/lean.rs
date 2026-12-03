//! Lean 4 for semguard, read with tree-sitter-lean4 (RFD0016).
//!
//! Each `.lean` file is summarized from its text alone, with the queries in `queries/`.
//! Its unit is its directory. `import` declarations resolve definitions, theorems,
//! structures, and inductives across module directories.

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, dotted_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Lean 4, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lean;

/// Lean 4's frontend.
pub type Frontend = Sitter<Lean>;

/// Lean 4's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("lean");

/// Lean 4 comments: `--` and `/- -/`, with `/--` and `/-!` for doc comments.
pub const LEAN_COMMENTS: Comments = Comments {
    line: &["--"],
    block: &[("/-", "-/")],
    doc: &["/--", "/-!"],
};

/// A Lean directory/module unit.
impl Units for Lean {
    const UNIT: &'static str = "module";
}

impl Grammar for Lean {
    const NAME: &'static str = "lean";
    const PREFIX: &'static str = "lean";
    const EXTENSIONS: &'static [&'static str] = &["lean"];
    const SKIPPED: &'static [&'static str] = &[".lake", "build", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/lean/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/lean/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = LEAN_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_lean4::language()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        dotted_parent(written)
    }
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

    use super::Lean;

    #[test]
    fn a_lean_file_is_its_directorys_module() {
        let unit = |path| Lean::unit(path, &[], "app");
        assert_eq!(unit("Shop/Order.lean"), Place::new("Shop", "Shop"));
        assert_eq!(unit("Main.lean"), Place::new(".", "app"));
    }

    #[test]
    fn import_names_its_parent_directory() {
        assert_eq!(Lean::import_path("App.Pricing.Prices"), ["App", "Pricing"]);
        assert_eq!(Lean::import_path("Prices"), ["Prices"]);
    }
}
