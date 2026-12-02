//! Differential check for incremental tree-sitter reparse (RFD0022): compares
//! [`Frontend::summarize_again`] against a fresh [`Frontend::summarize`] over random edits
//! of real source files.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use semguard_cache::Inputs;

use crate::frontend::Frontend;

/// Where `F` summarizes any file with `extension` under `dir` otherwise after edits made
/// at random, each summarized again from what it kept of the text before it, than
/// summarizing it from nothing: see [`reparse_disagreements`].
///
/// # Panics
///
/// If `dir` or a file under it can't be read.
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
