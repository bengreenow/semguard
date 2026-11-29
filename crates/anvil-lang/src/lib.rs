//! What anvil's frontends of summarized languages share (RFD0009, RFD0014): Swift's
//! (`anvil-lang-swift`), C#'s (`anvil-lang-csharp`) and Python's (`anvil-lang-python`).
//!
//! Each file is summarized from its text alone ([`summary::FileSummary`]: what it
//! declares, the names it writes, its imports, comments and the patterns rules name),
//! and the summary is kept by its content. Resolving every file's names against the
//! others' declarations makes the project's graph ([`resolve`]), whose core relations
//! are Rust's and TypeScript's; a file's syntax (`swift:*`, `cs:*`, `py:*`) is its own,
//! read one file at a time ([`facts`]).
//!
//! A language is a [`Frontend`]: how its files are found and grouped into units, how
//! one is summarized, and how its names are looked up ([`resolve::Scopes`]).

use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;

use anvil_cache::{Digest, FileCache, Found, Inputs};
use anvil_graph::{FactSet, Graph};
use rayon::prelude::*;

#[cfg(feature = "tree-sitter")]
pub mod constructs;
#[cfg(feature = "tree-sitter")]
pub mod matcher;
pub mod extract;
pub mod facts;
mod frontend;
#[cfg(feature = "tree-sitter")]
pub mod grammar;
pub mod ids;
pub mod layout;
pub mod resolve;
#[cfg(feature = "tree-sitter")]
pub mod sitter;
pub mod summary;
mod unit;
pub mod units;

pub use frontend::Frontend;
pub use summary::FileSummary;
pub use unit::{Place, Unit};

/// The key of the cache of `F`'s summaries.
#[must_use]
pub fn extractor_key<F: Frontend>() -> String {
    anvil_cache::extractor_key(F::NAME, F::VERSION)
}

/// Whether `relation` is `F`'s syntax.
#[must_use]
pub fn is_syntax<F: Frontend>(relation: &str) -> bool {
    F::SYNTAX.iter().any(|r| r.name == relation)
}

/// Whether a rule that reads `F`'s syntax one file at a time may read `relation`: its
/// syntax, or a core relation a file's facts have of it.
#[must_use]
pub fn of_a_file<F: Frontend>(relation: &str) -> bool {
    is_syntax::<F>(relation) || facts::OF_A_FILE.contains(&relation)
}

/// A file, summarized.
#[derive(Debug)]
pub struct Source<F> {
    /// Its path from the root, with `/`.
    pub name: Arc<str>,
    pub digest: Digest,
    pub summary: FileSummary,
    /// Its unit's index in [`Project::units`].
    pub unit: usize,
    frontend: PhantomData<fn() -> F>,
}

impl<F: Frontend> Source<F> {
    /// Its facts, as [`facts::facts`] has them.
    #[must_use]
    pub fn facts(&self) -> FactSet {
        facts::facts::<F>(&self.name, &self.summary)
    }
}

/// How each file's summary was found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileStats {
    pub by_stat: usize,
    pub by_content: usize,
    pub computed: usize,
}

/// A project's files of one language: what compiles each, and each one's summary.
#[derive(Debug)]
pub struct Project<F> {
    pub units: Vec<Unit>,
    /// Sorted by name.
    pub sources: Vec<Source<F>>,
    pub files: FileStats,
}

impl<F: Frontend> Project<F> {
    /// Adds the project's units, files and declarations to `graph`, with what each name
    /// written resolves to.
    pub fn resolve_into(&self, graph: &mut Graph) {
        let files: Vec<resolve::File<'_>> = self
            .sources
            .iter()
            .map(|source| resolve::File {
                name: &source.name,
                unit: source.unit,
                summary: &source.summary,
            })
            .collect();
        resolve::resolve::<F::Scopes>(graph, &self.units, &files);
    }
}

/// `F`'s files under `root` that a `.gitignore` doesn't ignore, nor `excluded`, each
/// summarized: kept in `cache` if it was, else now. A file that can't be read is left
/// out, as one that was removed would be.
pub fn load<F: Frontend>(
    root: &Path,
    cache: &FileCache,
    excluded: &(dyn Fn(&str) -> bool + Sync),
    inputs: &Inputs,
) -> Project<F> {
    let t0 = std::time::Instant::now();
    let layout = layout::layout::<F>(root, excluded, inputs);
    let t1 = t0.elapsed();
    let loaded: Vec<(Source<F>, Found)> = layout
        .files
        .into_par_iter()
        .filter_map(|file| {
            let loaded = cache
                .load(&file.name, &file.path, inputs, |bytes| {
                    let t = std::time::Instant::now();
                    let s = F::summarize(&String::from_utf8_lossy(bytes));
                    if std::env::var_os("SPIKE").is_some() {
                        eprintln!(
                            "spike summarize {} {}B {:?}",
                            file.name,
                            bytes.len(),
                            t.elapsed()
                        );
                    }
                    s
                })
                .ok()?;
            let source = Source {
                name: file.name.into(),
                digest: loaded.digest,
                summary: loaded.value,
                unit: file.unit,
                frontend: PhantomData,
            };
            Some((source, loaded.found))
        })
        .collect();
    if std::env::var_os("SPIKE").is_some() {
        eprintln!(
            "spike {} layout {:?} files {} load {:?}",
            F::NAME,
            t1,
            loaded.len(),
            t0.elapsed() - t1
        );
    }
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

/// The facts of `F`'s file at `path` (from the root) with `text`.
#[must_use]
pub fn file_facts<F: Frontend>(path: &str, text: &str) -> FactSet {
    facts::facts::<F>(path, &F::summarize(text))
}
