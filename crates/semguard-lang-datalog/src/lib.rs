//! Datalog for semguard (`.dl`): parses Datafox and Soufflé-style Datalog rules, facts,
//! queries, and comments into [`FileSummary`] and `datalog:*` AST facts.

mod parse;

use semguard_graph::Relation;
use semguard_lang::units::{UnitScopes, Units};
use semguard_lang::{
    FileSummary, Frontend as LangFrontend, NumberedFile, Place, Summarized, ast_relations,
};

/// Datalog, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Datalog;

/// Datalog's frontend.
pub type Frontend = Datalog;

/// Datalog's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("datalog");

impl Units for Datalog {
    const UNIT: &'static str = "module";
}

impl LangFrontend for Datalog {
    const NAME: &'static str = "datalog";
    const PREFIX: &'static str = "datalog";
    const EXTENSIONS: &'static [&'static str] = &["dl"];
    const SKIPPED: &'static [&'static str] = &[".semguard", "target", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;
    const USES_AST: bool = true;

    type Scopes = UnitScopes<Self>;
    type Parsed = parse::ParsedDatalog;

    fn summarize(text: &str) -> FileSummary {
        let parsed = parse::ParsedDatalog::parse(text);
        parse::summarize(&parsed)
    }

    fn summarize_with_parsed(text: &str) -> Summarized<Self::Parsed> {
        let parsed = parse::ParsedDatalog::parse(text);
        let summary = parse::summarize(&parsed);
        Summarized {
            summary,
            parsed: Some(parsed),
        }
    }

    fn parse_file(text: &str) -> Option<Self::Parsed> {
        Some(parse::ParsedDatalog::parse(text))
    }

    fn numbered_facts(
        path: &str,
        summary: &FileSummary,
        parsed: &Self::Parsed,
    ) -> Option<NumberedFile> {
        Some(parsed.emit_numbered(path, summary))
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        Place::directory(path, root_name)
    }
}
