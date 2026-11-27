//! A language anvil reads by summarizing each file.

use std::path::Path;

use anvil_graph::Relation;

use crate::resolve::Scopes;
use crate::summary::FileSummary;
use crate::unit::Place;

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

    /// The summary of a file with `text`.
    fn summarize(text: &str) -> FileSummary;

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
