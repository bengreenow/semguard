//! How a grammar's comments are read: their markers, and what's left without them.

use std::ops::Range;

use semguard_graph::comments::{self, Lines};

use crate::summary::{Comment, CommentKind};

/// How a language writes its comments.
#[derive(Debug, Clone, Copy)]
pub struct Comments {
    /// What starts a line comment: `//`, `#`, `--`, `;`.
    pub line: &'static [&'static str],
    /// What opens and closes a block comment: `/*` and `*/`.
    pub block: &'static [(&'static str, &'static str)],
    /// What starts a documentation comment: `///`, `/**`, `##`. Longer markers of the
    /// same character (`////`) are plain comments.
    pub doc: &'static [&'static str],
}

/// `//` and `/* */`, with `///`, `//!`, `/**` and `/*!` for documentation.
pub const C_COMMENTS: Comments = Comments {
    line: &["//"],
    block: &[("/*", "*/")],
    doc: &["///", "//!", "/**", "/*!"],
};

/// `#`, with `##` for documentation.
pub const HASH_COMMENTS: Comments = Comments {
    line: &["#"],
    block: &[],
    doc: &["##"],
};

/// What each comment of `text` at `spans` says, read with `style`'s markers.
pub(super) fn file_comments(text: &str, spans: &[Range<usize>], style: &Comments) -> Vec<Comment> {
    let bytes = text.as_bytes();
    let trimmed: Vec<Range<usize>> = spans
        .iter()
        .map(|span| {
            let mut end = span.end.min(bytes.len());
            while end > span.start && matches!(bytes[end - 1], b'\n' | b'\r') {
                end -= 1;
            }
            span.start..end
        })
        .collect();
    let lines = Lines::of(text);
    trimmed
        .iter()
        .enumerate()
        .map(|(at, span)| {
            let written = &text[span.clone()];
            let Said { kind, text: said } = read_comment(written, style);
            Comment {
                kind,
                text: said,
                line: lines.line_of(span.start),
                placement: comments::placement(text, &trimmed, at),
            }
        })
        .collect()
}

/// Whether `written` starts with the documentation marker `marker`: `////` doesn't start
/// with `///`, and `/**/` doesn't start with `/**`.
fn is_doc_marker(written: &str, marker: &str) -> bool {
    let Some(rest) = written.strip_prefix(marker) else {
        return false;
    };
    let repeated = marker.chars().all(|c| marker.starts_with(c));
    let longer = repeated && rest.starts_with(&marker[..1]);
    let empty_block = marker.ends_with('*') && rest.starts_with('/');
    !longer && !empty_block
}

/// What a comment says: its kind, and its text without its markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub kind: CommentKind,
    pub text: String,
}

/// What kind of comment `written` is, and what it says without its markers.
#[must_use]
pub fn read_comment(written: &str, style: &Comments) -> Said {
    let is_doc = style
        .doc
        .iter()
        .any(|marker| is_doc_marker(written, marker));
    for (open, close) in style.block {
        if let Some(inner) = written.strip_prefix(open) {
            let inner = inner.strip_suffix(close).unwrap_or(inner);
            let inner = inner.trim_start_matches(['*', '!', '-', '|']);
            let said: Vec<&str> = inner
                .lines()
                .map(|line| line.trim().trim_start_matches('*').trim())
                .collect();
            let kind = if is_doc {
                CommentKind::Doc
            } else {
                CommentKind::Block
            };
            return Said {
                kind,
                text: said.join("\n").trim().to_owned(),
            };
        }
    }
    let marker = style
        .line
        .iter()
        .filter(|marker| written.starts_with(*marker))
        .max_by_key(|marker| marker.len());
    let said: Vec<&str> = written
        .lines()
        .map(|line| {
            let line = line.trim();
            let Some(marker) = marker else { return line };
            let repeat = marker.chars().next().unwrap_or(' ');
            line.strip_prefix(marker)
                .map_or(line, |rest| rest.trim_start_matches([repeat, '!']))
                .trim()
        })
        .collect();
    let kind = if is_doc {
        CommentKind::Doc
    } else {
        CommentKind::Line
    };
    Said {
        kind,
        text: said.join("\n").trim().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{C_COMMENTS, HASH_COMMENTS, Said, read_comment};
    use crate::summary::CommentKind;

    #[test]
    fn a_comment_is_read_without_its_markers() {
        assert_eq!(
            read_comment("// hi", &C_COMMENTS),
            Said {
                kind: CommentKind::Line,
                text: "hi".to_owned()
            }
        );
        assert_eq!(
            read_comment("/// hi", &C_COMMENTS),
            Said {
                kind: CommentKind::Doc,
                text: "hi".to_owned()
            }
        );
        assert_eq!(read_comment("//// hi", &C_COMMENTS).kind, CommentKind::Line);
        assert_eq!(
            read_comment("/* a\n * b */", &C_COMMENTS),
            Said {
                kind: CommentKind::Block,
                text: "a\nb".to_owned()
            }
        );
        assert_eq!(read_comment("/** a */", &C_COMMENTS).kind, CommentKind::Doc);
        assert_eq!(read_comment("/**/", &C_COMMENTS).kind, CommentKind::Block);
        assert_eq!(
            read_comment("# hi", &HASH_COMMENTS),
            Said {
                kind: CommentKind::Line,
                text: "hi".to_owned()
            }
        );
        assert_eq!(read_comment("## hi", &HASH_COMMENTS).kind, CommentKind::Doc);
    }
}
