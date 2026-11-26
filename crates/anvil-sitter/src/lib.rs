//! Swift and C# for anvil, read with tree-sitter (RFD0009).
//!
//! Each file is summarized from its text alone ([`summary::FileSummary`]: what it
//! declares, the names it writes, its imports, comments and the patterns rules name),
//! and the summary is kept by its content. Resolving every file's names against the
//! others' declarations makes the project's graph ([`resolve`]), whose core relations
//! are Rust's and TypeScript's; a file's syntax (`swift:*`, `cs:*`) is its own, read one
//! file at a time ([`facts`]).

use std::path::Path;
use std::sync::Arc;

use anvil_cache::{Digest, FileCache, Found, Inputs};
use anvil_graph::{FactSet, Graph};
use rayon::prelude::*;

pub mod csharp;
pub mod extract;
pub mod facts;
pub mod ids;
pub mod layout;
pub mod resolve;
pub mod summary;
pub mod swift;

pub use layout::{Languages, Unit};
pub use summary::FileSummary;

/// The name and version of the summaries the cache keeps: see [`summary::VERSION`].
pub const EXTRACTOR: (&str, u32) = ("sitter", summary::VERSION);

/// The key of the cache of Swift and C# summaries.
#[must_use]
pub fn extractor_key() -> String {
    anvil_cache::extractor_key(EXTRACTOR.0, EXTRACTOR.1)
}

/// A language read with tree-sitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Language {
    Swift,
    CSharp,
}

impl Language {
    /// The prefix of its relations, and of its units' ids.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Swift => "swift",
            Self::CSharp => "cs",
        }
    }

    /// The language of files with `extension`, if it's one of these.
    #[must_use]
    pub fn of_extension(extension: &str) -> Option<Self> {
        match extension {
            "swift" => Some(Self::Swift),
            "cs" => Some(Self::CSharp),
            _ => None,
        }
    }

    /// The language of the file at `path`, if it's one of these.
    #[must_use]
    pub fn of_path(path: &str) -> Option<Self> {
        Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Self::of_extension)
    }

    /// Its syntax relations, with their arities.
    #[must_use]
    pub const fn syntax(self) -> &'static [(&'static str, usize)] {
        match self {
            Self::Swift => facts::SWIFT,
            Self::CSharp => facts::CSHARP,
        }
    }

    /// The summary of a file of this language.
    #[must_use]
    pub fn summarize(self, text: &str) -> FileSummary {
        match self {
            Self::Swift => swift::summarize(text),
            Self::CSharp => csharp::summarize(text),
        }
    }
}

/// The language whose syntax `relation` is, if it's Swift's or C#'s.
#[must_use]
pub fn syntax_of(relation: &str) -> Option<Language> {
    [Language::Swift, Language::CSharp]
        .into_iter()
        .find(|language| language.syntax().iter().any(|(r, _)| *r == relation))
}

/// Whether a rule that reads `language`'s syntax one file at a time may read
/// `relation`: its syntax, or a core relation a file's facts have of it.
#[must_use]
pub fn of_a_file(language: Language, relation: &str) -> bool {
    language.syntax().iter().any(|(r, _)| *r == relation) || facts::OF_A_FILE.contains(&relation)
}

/// A file, summarized.
#[derive(Debug, Clone)]
pub struct Source {
    /// Its path from the root, with `/`.
    pub name: Arc<str>,
    pub language: Language,
    pub digest: Digest,
    pub summary: FileSummary,
    /// Its unit's index in [`Project::units`].
    pub unit: usize,
}

impl Source {
    /// Its facts, as [`facts::facts`] has them.
    #[must_use]
    pub fn facts(&self) -> FactSet {
        facts::facts(self.language, &self.name, &self.summary)
    }
}

/// How each file's summary was found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileStats {
    pub by_stat: usize,
    pub by_content: usize,
    pub computed: usize,
}

/// A project's Swift and C#: what compiles each file, and each file's summary.
#[derive(Debug, Clone, Default)]
pub struct Project {
    pub units: Vec<Unit>,
    /// Sorted by name.
    pub sources: Vec<Source>,
    pub files: FileStats,
}

impl Project {
    /// Adds the project's units, files and declarations to `graph`, with what each name
    /// written resolves to.
    pub fn resolve_into(&self, graph: &mut Graph) {
        let files: Vec<resolve::File<'_>> = self
            .sources
            .iter()
            .map(|source| resolve::File {
                name: &source.name,
                language: source.language,
                unit: source.unit,
                summary: &source.summary,
            })
            .collect();
        resolve::resolve(graph, &self.units, &files);
    }
}

/// The Swift and C# files under `root` (of `languages`) that a `.gitignore` doesn't
/// ignore, nor `excluded`, each summarized: kept in `cache` if it was, else now. A file
/// that can't be read is left out, as one that was removed would be.
pub fn load(
    root: &Path,
    cache: &FileCache,
    excluded: &(dyn Fn(&str) -> bool + Sync),
    inputs: &Inputs,
    languages: Languages,
) -> Project {
    let layout = layout::layout(root, excluded, inputs, languages);
    let loaded: Vec<(Source, Found)> = layout
        .files
        .into_par_iter()
        .filter_map(|file| {
            let language = file.language;
            let loaded = cache
                .load(&file.name, &file.path, inputs, |bytes| {
                    language.summarize(&String::from_utf8_lossy(bytes))
                })
                .ok()?;
            let source = Source {
                name: file.name.into(),
                language,
                digest: loaded.digest,
                summary: loaded.value,
                unit: file.unit,
            };
            Some((source, loaded.found))
        })
        .collect();
    let mut files = FileStats::default();
    let sources = loaded
        .into_iter()
        .map(|(source, found)| {
            match found {
                Found::ByStat => files.by_stat += 1,
                Found::ByContent => files.by_content += 1,
                Found::Computed => files.computed += 1,
            }
            source
        })
        .collect();
    Project {
        units: layout.units,
        sources,
        files,
    }
}

/// The facts of the file at `path` (from the root) with `text`, if it's Swift or C#.
#[must_use]
pub fn file_facts(path: &str, text: &str) -> Option<FactSet> {
    let language = Language::of_path(path)?;
    Some(facts::facts(language, path, &language.summarize(text)))
}
