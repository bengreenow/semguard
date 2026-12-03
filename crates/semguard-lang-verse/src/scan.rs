//! Comment scanning and comment-preserving stripping for Verse (`#` and nested `<# ... #>`).

use std::ops::Range;

use semguard_graph::comments::{self, Lines};
use semguard_lang::summary::{Comment, CommentKind};

pub(crate) struct RawComment {
    pub(crate) span: Range<usize>,
    pub(crate) kind: CommentKind,
}

pub(crate) struct Scanned {
    pub(crate) comments: Vec<Comment>,
    pub(crate) stripped: String,
}

/// Scans all `#` line comments and nested `<# ... #>` block comments in `text`,
/// skipping string literals, and returns both the structured [`Comment`] list and
/// a comment-stripped copy of `text` that preserves every newline byte.
pub(crate) fn scan_and_strip(text: &str) -> Scanned {
    let raw = find_raw_comments(text);
    let stripped = strip_spans(text, &raw);
    let spans: Vec<Range<usize>> = raw.iter().map(|c| c.span.clone()).collect();
    let lines = Lines::of(text);
    let comments = raw
        .iter()
        .enumerate()
        .map(|(at, item)| Comment {
            kind: item.kind,
            text: comment_body(&text[item.span.clone()], item.kind),
            line: lines.line_of(item.span.start),
            placement: comments::placement(text, &spans, at),
        })
        .collect();
    Scanned { comments, stripped }
}

fn find_raw_comments(text: &str) -> Vec<RawComment> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i = skip_string(bytes, i);
            continue;
        }
        if bytes[i] == b'<' && bytes.get(i + 1) == Some(&b'#') {
            let end = skip_block_comment(bytes, i);
            out.push(RawComment {
                span: i..end,
                kind: CommentKind::Block,
            });
            i = end;
            continue;
        }
        if bytes[i] == b'#' {
            let end = skip_line_comment(bytes, i);
            out.push(RawComment {
                span: i..end,
                kind: CommentKind::Line,
            });
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

fn skip_string(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'"' {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn skip_line_comment(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
        i += 1;
    }
    i
}

fn skip_block_comment(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 2;
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'<' && bytes.get(i + 1) == Some(&b'#') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'#' && bytes.get(i + 1) == Some(&b'>') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

fn strip_spans(text: &str, comments: &[RawComment]) -> String {
    if comments.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for comment in comments {
        out.push_str(&text[cursor..comment.span.start]);
        for ch in text[comment.span.clone()].chars() {
            out.push(if ch == '\n' { '\n' } else { ' ' });
        }
        cursor = comment.span.end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn comment_body(written: &str, kind: CommentKind) -> String {
    match kind {
        CommentKind::Line => written.trim_start_matches('#').trim().to_owned(),
        CommentKind::Block | CommentKind::Doc => written
            .strip_prefix("<#")
            .unwrap_or(written)
            .strip_suffix("#>")
            .unwrap_or(written)
            .trim()
            .to_owned(),
    }
}
