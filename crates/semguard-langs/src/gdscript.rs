//! `GDScript` (Godot) for semguard, read with `tree-sitter-gdscript` (RFD0016).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit, slash_parent};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// `GDScript`, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Gdscript;

/// `GDScript`'s frontend.
pub type Frontend = Sitter<Gdscript>;

/// `GDScript`'s syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("gdscript");

/// `GDScript` comments: `#`, with `##` for doc comments.
pub const GDSCRIPT_COMMENTS: Comments = Comments {
    line: &["#"],
    block: &[],
    doc: &["##"],
};

impl Units for Gdscript {
    const UNIT: &'static str = "module";
}

impl Grammar for Gdscript {
    const NAME: &'static str = "gdscript";
    const PREFIX: &'static str = "gdscript";
    const EXTENSIONS: &'static [&'static str] = &["gd"];
    const SKIPPED: &'static [&'static str] =
        &[".godot", ".import", "addons", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/gdscript/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/gdscript/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["/", "."];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = GDSCRIPT_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_gdscript::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        let stripped = written
            .trim_matches(|c| c == '"' || c == '\'')
            .trim_start_matches("res://");
        slash_parent(stripped, &["gd", "tscn", "tres"])
    }
}
