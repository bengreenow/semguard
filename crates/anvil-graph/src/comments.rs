//! What comments say, in any language with `//` and `/* */` comments: their text without
//! their markers, and the code a comment alone on its lines leads.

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

/// The first line of the code the comment `spans[at]` leads, if it's on lines of its own,
/// with no other comment right above or below it: nothing but whitespace before it on its
/// line, nor between it and the comment before it or the code after it, and the code on
/// a later line. A paragraph of `//` lines is several comments, the last of which would
/// say little alone: none leads code. `spans` are every comment of `text`, in order.
#[must_use]
pub fn code_led(text: &str, spans: &[Range<usize>], at: usize) -> Option<String> {
    let span = &spans[at];
    let previous = at.checked_sub(1).map(|before| &spans[before]);
    if previous.is_some_and(|other| text[other.end..span.start].trim().is_empty()) {
        return None;
    }
    let own_line = text[..span.start]
        .trim_end_matches([' ', '\t'])
        .chars()
        .last()
        .is_none_or(|c| c == '\n');
    if !own_line {
        return None;
    }
    let rest = &text[span.end..];
    let next = span.end + rest.len() - rest.trim_start().len();
    if spans.get(at + 1).is_some_and(|other| other.start == next) {
        return None;
    }
    let rest = &text[next..];
    let first = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let later = text[span.end..next].contains('\n');
    (later && !first.trim().is_empty()).then(|| first.trim().to_owned())
}
