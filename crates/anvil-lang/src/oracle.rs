//! anvil's [`Patterns`] against tree-sitter's own `Query` ([`by_query`]), over the same
//! `sites.scm` (RFD0019): what each grammar crate's tests compare, over its samples and
//! its pack's fixture, and over any project's files. And a file summarized again after an
//! edit, from what its frontend kept of it ([`Frontend::summarize_again`]), against the
//! same file summarized from nothing ([`reparse_disagreements`]).

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anvil_cache::Inputs;
use tree_sitter::{Language, Query};

use crate::constructs::{Construct, by_query};
use crate::frontend::Frontend;
use crate::patterns::{self, Patterns};

/// One `sites.scm`, compiled by tree-sitter and by anvil.
pub struct Oracle {
    query: Query,
    patterns: Patterns,
    parser: tree_sitter::Parser,
    /// How long each took to compile.
    pub compiled: Engines,
    /// How long each took to match, over every text compared so far.
    pub matched: Engines,
    /// How many texts it compared, and how many constructs tree-sitter found in them.
    pub texts: usize,
    pub constructs: usize,
}

impl std::fmt::Debug for Oracle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Oracle")
            .field("compiled", &self.compiled)
            .field("matched", &self.matched)
            .field("texts", &self.texts)
            .field("constructs", &self.constructs)
            .finish_non_exhaustive()
    }
}

/// A duration for each engine.
#[derive(Debug, Clone, Copy, Default)]
pub struct Engines {
    pub query: Duration,
    pub patterns: Duration,
}

impl Oracle {
    /// # Panics
    ///
    /// If either doesn't compile `source`.
    #[must_use]
    pub fn new(language: &Language, source: &str) -> Self {
        let started = Instant::now();
        let query = Query::new(language, source).expect("tree-sitter compiles it");
        let query_took = started.elapsed();
        let started = Instant::now();
        let patterns = patterns::compile(language, source);
        let patterns_took = started.elapsed();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(language).expect("a grammar");
        Self {
            query,
            patterns,
            parser,
            compiled: Engines {
                query: query_took,
                patterns: patterns_took,
            },
            matched: Engines::default(),
            texts: 0,
            constructs: 0,
        }
    }

    /// Where the two read `text` differently, construct by construct: its kind, line,
    /// bytes, the construct around it, and its parts in order. Empty if they agree.
    ///
    /// # Panics
    ///
    /// If `text` doesn't parse.
    pub fn disagreements(&mut self, text: &str) -> Vec<String> {
        let tree = self.parser.parse(text, None).expect("a tree");
        let started = Instant::now();
        let expected = by_query(&self.query, &tree, text);
        self.matched.query += started.elapsed();
        let started = Instant::now();
        let found = self.patterns.constructs(&tree, text);
        self.matched.patterns += started.elapsed();
        self.texts += 1;
        self.constructs += expected.len();
        let mut counts: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
        for construct in &expected {
            *counts.entry(written(construct)).or_default() += 1;
        }
        for construct in &found {
            *counts.entry(written(construct)).or_default() -= 1;
        }
        counts
            .into_iter()
            .filter(|(_, count)| *count != 0)
            .map(|(construct, count)| {
                let which = if count > 0 { "missing" } else { "extra" };
                format!("{which} {construct}")
            })
            .collect()
    }

    /// [`Self::disagreements`] in each file under `dir` named `*.<extension>`, after its
    /// path. They're read like a project's ([`Inputs`]).
    ///
    /// # Panics
    ///
    /// If a file or a directory can't be read.
    pub fn disagreements_under(&mut self, dir: &Path, extension: &str) -> Vec<String> {
        let inputs = Inputs::new();
        let mut files = Vec::new();
        sources(&inputs, dir, extension, &mut files);
        let mut disagree = Vec::new();
        for file in &files {
            let text = inputs.read_to_string(file).expect("reads");
            for difference in self.disagreements(&text) {
                disagree.push(format!("{}: {difference}", file.display()));
            }
        }
        disagree
    }
}

impl std::fmt::Display for Oracle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ms = |took: Duration| took.as_secs_f64() * 1e3;
        write!(
            f,
            "{} texts, {} constructs; compiled: Query {:.2} ms, Patterns {:.2} ms; matched: Query {:.2} ms, Patterns {:.2} ms",
            self.texts,
            self.constructs,
            ms(self.compiled.query),
            ms(self.compiled.patterns),
            ms(self.matched.query),
            ms(self.matched.patterns),
        )
    }
}

/// The files under `dir` named `*.<extension>`, in order.
/// Where `F` summarizes one of its files under `dir` (by `extension`) otherwise after
/// edits made at random, each summarized again from what it kept of the text before it,
/// than from nothing: as [`reparse_disagreements`] says.
///
/// # Panics
///
/// If `dir` can't be listed, or a file in it read.
#[must_use]
pub fn reparse_disagreements_under<F: Frontend>(
    dir: &Path,
    extension: &str,
    seeds: RangeInclusive<u64>,
    edits: u64,
) -> Vec<String> {
    let inputs = Inputs::new();
    let mut files = Vec::new();
    sources(&inputs, dir, extension, &mut files);
    let mut disagree = Vec::new();
    for file in &files {
        let text = inputs.read_to_string(file).expect("reads");
        for difference in reparse_disagreements::<F>(&text, seeds.clone(), edits) {
            disagree.push(format!("{}: {difference}", file.display()));
        }
    }
    disagree
}

/// Where `F` summarizes `text` otherwise after edits made at random, each summarized
/// again from what it kept of the text before it ([`Frontend::summarize_again`]), than
/// summarizing it from nothing ([`Frontend::summarize`]): for each seed, `edits` edits of
/// lines and of spans of bytes, and the first after which the summaries differ.
#[must_use]
pub fn reparse_disagreements<F: Frontend>(
    text: &str,
    seeds: RangeInclusive<u64>,
    edits: u64,
) -> Vec<String> {
    let mut disagree = Vec::new();
    for seed in seeds {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut now = text.to_owned();
        let mut kept = F::summarize_again(&now, None).parsed;
        for done in 1..=edits {
            now = rng.edit(&now);
            let again = F::summarize_again(&now, kept.take());
            if again.summary != F::summarize(&now) {
                disagree.push(format!("seed {seed}, after {done} edits:\n{now}"));
                break;
            }
            kept = again.parsed;
        }
    }
    disagree
}

/// A deterministic generator of edits: the same seed makes the same ones.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number below `bound`, which isn't 0.
    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap_or(u64::MAX)).unwrap_or(0)
    }

    /// `text`, edited: a span deleted, or copied elsewhere; a line repeated, deleted, or
    /// put after a blank one; or a character changed.
    fn edit(&mut self, text: &str) -> String {
        let at = |rng: &mut Self| boundary(text, rng.below(text.len() + 1));
        let start = at(self);
        let end = boundary(text, start + 1 + self.below(64));
        let line = line_around(text, start);
        let mut now = String::with_capacity(text.len() + 64);
        match self.below(6) {
            0 => {
                now.push_str(&text[..start]);
                now.push_str(&text[end..]);
            }
            1 => {
                let to = at(self);
                now.push_str(&text[..to]);
                now.push_str(&text[start..end]);
                now.push_str(&text[to..]);
            }
            2 => {
                now.push_str(&text[..line.end]);
                now.push_str(&text[line.clone()]);
                now.push_str(&text[line.end..]);
            }
            3 => {
                now.push_str(&text[..line.start]);
                now.push_str(&text[line.end..]);
            }
            4 => {
                now.push_str(&text[..line.start]);
                now.push('\n');
                now.push_str(&text[line.start..]);
            }
            _ => {
                let next = boundary(text, start + 1);
                now.push_str(&text[..start]);
                now.push(['x', '(', '{', '}', ';', ' ', '"'][self.below(7)]);
                now.push_str(&text[next..]);
            }
        }
        now
    }
}

/// The first character boundary of `text` at `at` or after it.
fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// The line of `text` the byte `at` is in, with its newline.
fn line_around(text: &str, at: usize) -> std::ops::Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let end = text[at..]
        .find('\n')
        .map_or(text.len(), |newline| at + newline + 1);
    start..end
}

fn sources(inputs: &Inputs, dir: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    for path in inputs.read_dir(dir).expect("lists") {
        if inputs.is_dir(&path) {
            sources(inputs, &path, extension, found);
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
}

/// A construct as [`Oracle`] compares it.
fn written(construct: &Construct<'_>) -> String {
    let parts: Vec<String> = construct
        .parts
        .iter()
        .map(|p| format!("{}={}:{}/{}", p.role, p.node, p.text, p.children))
        .collect();
    format!(
        "{}@{} {:?} in {:?}: {}",
        construct.kind,
        construct.node.start_position().row + 1,
        construct.node.byte_range(),
        construct.outer,
        parts.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use tree_sitter::Query;

    use crate::constructs::{Construct, by_query};
    use crate::patterns;

    fn java() -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    #[test]
    fn a_construct_has_the_parts_of_its_kind_once_each_in_the_order_written() {
        let source = "(catch_clause (catch_formal_parameter (catch_type (type_identifier) @catch.type) name: (identifier) @catch.name) body: (block) @catch.body) @site.catch";
        let query = Query::new(&java(), source).expect("compiles");
        let text = "class A { void f() { try { g(); } catch (IOException | Error e) {\n} } }";
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&java()).expect("a grammar");
        let tree = parser.parse(text, None).expect("parses");
        let parts = |found: &[Construct<'_>]| -> Vec<(String, String, u32)> {
            assert_eq!(found.len(), 1);
            found[0]
                .parts
                .iter()
                .map(|p| (p.role.clone(), p.text.clone(), p.children))
                .collect()
        };
        let expected: Vec<(String, String, u32)> = [
            ("type", "IOException", 0),
            ("type", "Error", 0),
            ("name", "e", 0),
            ("body", "", 0),
        ]
        .into_iter()
        .map(|(role, text, children)| (role.to_owned(), text.to_owned(), children))
        .collect();
        assert_eq!(parts(&by_query(&query, &tree, text)), expected);
        let patterns = patterns::compile(&java(), source);
        assert_eq!(parts(&patterns.constructs(&tree, text)), expected);
    }
}
