//! What comments say, in any language with `//` and `/* */` comments: their text without
//! their markers, and where each is written among the code and the other comments.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// What a comment is, by how it's written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommentKind {
    /// `//`.
    Line,
    /// `/* */`.
    Block,
    /// `///`, `//!`, `/** */` and `/*! */`.
    Doc,
}

impl CommentKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Block => "block",
            Self::Doc => "doc",
        }
    }
}

/// A comment's text: without its delimiters (a documentation line's third character,
/// `///` and `//!`, is one), nor a block's leading `*`s, trimmed.
#[must_use]
pub fn text(comment: &str) -> String {
    let block = comment.starts_with("/*");
    let doc =
        (comment.starts_with("///") && !comment.starts_with("////")) || comment.starts_with("//!");
    let inner = if block {
        comment
            .trim_start_matches("/*")
            .trim_start_matches(['*', '!'])
            .trim_end_matches("*/")
    } else {
        let inner = comment.trim_start_matches("//");
        if doc {
            inner.get(1..).unwrap_or_default()
        } else {
            inner
        }
    };
    let lines: Vec<&str> = inner
        .lines()
        .map(|line| {
            let line = line.trim();
            if block {
                line.trim_start_matches('*').trim()
            } else {
                line
            }
        })
        .collect();
    lines.join("\n").trim().to_owned()
}

/// The lines of a text, to find the line a byte is on.
#[derive(Debug, Clone)]
pub struct Lines(Vec<usize>);

impl Lines {
    #[must_use]
    pub fn of(text: &str) -> Self {
        Self(
            std::iter::once(0)
                .chain(text.match_indices('\n').map(|(at, _)| at + 1))
                .collect(),
        )
    }

    /// The 1-based line the byte `at` is on.
    #[must_use]
    pub fn line_of(&self, at: usize) -> u32 {
        u32::try_from(self.0.partition_point(|&start| start <= at)).unwrap_or(u32::MAX)
    }
}

/// Where a comment is written among its file's code and its other comments: what a rule
/// needs to decide which code a comment speaks of. It decides nothing itself (RFD0023).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// Something is written before it on its first line: code, or another comment.
    pub text_before: bool,
    /// Something is written after it on its last line: code, or another comment.
    pub text_after: bool,
    /// The next comment follows it with nothing but whitespace between: a paragraph of
    /// `//` lines is several comments, each running on to the next.
    pub runs_on: bool,
    /// The first line of the code right after it, if nothing but whitespace comes between
    /// and the code starts on a later line.
    pub code: Option<String>,
}

/// Where the comment `spans[at]` is written in `text`. `spans` are every comment of
/// `text`, in order.
#[must_use]
pub fn placement(text: &str, spans: &[Range<usize>], at: usize) -> Placement {
    let span = &spans[at];
    let text_before = text[..span.start]
        .trim_end_matches([' ', '\t'])
        .chars()
        .last()
        .is_some_and(|c| c != '\n');
    let rest = &text[span.end..];
    let next = span.end + rest.len() - rest.trim_start().len();
    let later = text[span.end..next].contains('\n');
    let runs_on = spans.get(at + 1).is_some_and(|other| other.start == next);
    let first = &text[next..];
    let first = first[..first.find('\n').unwrap_or(first.len())].trim();
    let code = (later && !runs_on && !first.is_empty()).then(|| first.to_owned());
    Placement {
        text_before,
        text_after: next < text.len() && !later,
        runs_on,
        code,
    }
}
