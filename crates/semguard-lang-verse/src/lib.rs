//! Verse for semguard (`.verse`): parses Epic Games Verse modules, classes, structs,
//! interfaces, enums, functions, effects, concurrency blocks, and comments into
//! [`FileSummary`] and `verse:*` AST facts.

mod parse;
mod scan;

use semguard_graph::Relation;
use semguard_lang::units::{UnitScopes, Units};
use semguard_lang::{
    FileSummary, Frontend as LangFrontend, NumberedFile, Place, Summarized, ast_relations,
};

/// Verse, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Verse;

/// Verse's frontend.
pub type Frontend = Verse;

/// Verse's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("verse");

impl Units for Verse {
    const UNIT: &'static str = "module";
}

impl LangFrontend for Verse {
    const NAME: &'static str = "verse";
    const PREFIX: &'static str = "verse";
    const EXTENSIONS: &'static [&'static str] = &["verse"];
    const SKIPPED: &'static [&'static str] = &[
        "Saved",
        "Intermediate",
        "DerivedDataCache",
        "node_modules",
        ".git",
    ];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;
    const USES_AST: bool = true;

    type Scopes = UnitScopes<Self>;
    type Parsed = parse::ParsedVerse;

    fn summarize(text: &str) -> FileSummary {
        let parsed = parse::ParsedVerse::parse(text);
        parse::summarize(&parsed)
    }

    fn summarize_with_parsed(text: &str) -> Summarized<Self::Parsed> {
        let parsed = parse::ParsedVerse::parse(text);
        let summary = parse::summarize(&parsed);
        Summarized {
            summary,
            parsed: Some(parsed),
        }
    }

    fn parse_file(text: &str) -> Option<Self::Parsed> {
        Some(parse::ParsedVerse::parse(text))
    }

    fn numbered_facts(
        path: &str,
        summary: &FileSummary,
        parsed: &Self::Parsed,
    ) -> Option<NumberedFile> {
        Some(parse::numbered(path, summary, parsed))
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        Place::directory(path, root_name)
    }
}
