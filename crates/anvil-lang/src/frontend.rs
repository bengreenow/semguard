//! A language anvil reads by summarizing each file.

use std::path::Path;

use anvil_graph::Relation;

use crate::resolve::Scopes;
use crate::summary::FileSummary;
use crate::unit::Place;

/// A file's summary, and what its frontend keeps of the file to summarize it again.
#[derive(Debug)]
pub struct Summarized<P> {
    pub summary: FileSummary,
    pub parsed: Option<P>,
}

/// A language anvil reads by summarizing each file.
pub trait Frontend: Send + Sync + 'static {
    /// Its name, as a program says it, and the key of its summaries' cache: `swift`.
    const NAME: &'static str;
    /// The prefix of its relations and of its units' ids: `swift`, `cs`, `py`.
    const PREFIX: &'static str;
    /// The extensions of its files.
    const EXTENSIONS: &'static [&'static str];
    /// Directories that hold what's built or fetched, never a project's own code.
    const SKIPPED: &'static [&'static str];
    /// Its syntax relations, made with [`syntax_relations!`].
    const SYNTAX: &'static [Relation];
    /// The kinds of its `syntax` relation: how code is written where a rule may care.
    const SITES: &'static [&'static str];
    /// Its summary format's version: summaries of another are extracted again. Bump it
    /// whenever what's extracted changes.
    const VERSION: u32;

    /// How its names are looked up.
    type Scopes: Scopes;

    /// What it keeps of a file it summarized, to summarize the file again sooner after an
    /// edit: a tree-sitter frontend's text and tree ([`crate::sitter::Parsed`]); `()` for
    /// one that keeps nothing.
    type Parsed: Send + 'static;

    /// The summary of a file with `text`.
    fn summarize(text: &str) -> FileSummary;

    /// The summary of a file with `text`, as [`Frontend::summarize`] makes it, made from
    /// what was kept of the file when it was last summarized (`before`); and what to keep
    /// of it now. By default, nothing is kept.
    fn summarize_again(text: &str, before: Option<Self::Parsed>) -> Summarized<Self::Parsed> {
        let _ = before;
        Summarized {
            summary: Self::summarize(text),
            parsed: None,
        }
    }

    /// Whether the file named `name` says where a unit is (a `.csproj`, an
    /// `__init__.py`): [`Frontend::unit`] is given every such file's path.
    fn is_marker(name: &str) -> bool {
        let _ = name;
        false
    }

    /// The unit of the file at `path`, given the paths of the project's markers
    /// (sorted) and the root's name.
    fn unit(path: &str, markers: &[String], root_name: &str) -> Place;

    /// Whether `path` is one of its files.
    fn reads(path: &str) -> bool {
        Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| Self::EXTENSIONS.contains(&e))
    }
}
