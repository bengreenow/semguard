//! A file's comments, which `syn` drops: found by scanning its text, past strings,
//! raw strings, characters and lifetimes, so a `//` inside a string isn't one.

use std::ops::Range;
use std::sync::Arc;

use anvil_graph::comments::{self, Lines};
use anvil_graph::{Atoms, FactSet, FactValue};

use crate::summary::{Comment, CommentKind};

/// `rust:comment(C, Kind, Text, File, Line)`, `rust:comment_word(C, Word)`,
/// `rust:comment_beside(C, Side)`, `rust:comment_run(C, Next)` and
/// `rust:comment_code_word(C, Word)` of the file at `path`, as `ts:comment` and the rest
/// are: `C` is the file and the comment's place in it (`src/lib.rs~c3`).
#[must_use]
pub fn facts(path: &str, comments: &[Comment]) -> FactSet {
    let file: Arc<str> = path.into();
    let mut atoms = Atoms::default();
    let mut facts = FactSet::new();
    let ids: Vec<FactValue> = (0..comments.len())
        .map(|n| FactValue::Str(format!("{file}~c{n}").into()))
        .collect();
    for (comment, (n, id)) in comments.iter().zip(ids.iter().enumerate()) {
        facts.insert(
            "rust:comment",
            vec![
                id.clone(),
                comment.kind.as_str().into(),
                atoms.get(&comment.text),
                Arc::clone(&file).into(),
                comment.line.into(),
            ],
        );
        for word in anvil_graph::words(&comment.text) {
            facts.insert("rust:comment_word", vec![id.clone(), word.as_str().into()]);
        }
        let placement = &comment.placement;
        if placement.text_before {
            facts.insert("rust:comment_beside", vec![id.clone(), "before".into()]);
        }
        if placement.text_after {
            facts.insert("rust:comment_beside", vec![id.clone(), "after".into()]);
        }
        if placement.runs_on
            && let Some(next) = ids.get(n + 1)
        {
            facts.insert("rust:comment_run", vec![id.clone(), next.clone()]);
        }
        for word in placement
            .code
            .as_deref()
            .map_or_else(Vec::new, anvil_graph::code_words)
        {
            facts.insert(
                "rust:comment_code_word",
                vec![id.clone(), word.as_str().into()],
            );
        }
    }
    facts
}

/// Every comment in `text`, in order.
#[must_use]
pub fn comments(text: &str) -> Vec<Comment> {
    let spans = spans(text.as_bytes());
    let lines = Lines::of(text);
    let ranges: Vec<Range<usize>> = spans.iter().map(|span| span.start..span.end).collect();
    spans
        .iter()
        .enumerate()
        .map(|(at, span)| Comment {
            kind: span.kind,
            text: comments::text(&text[span.start..span.end]),
            line: lines.line_of(span.start),
            placement: comments::placement(text, &ranges, at),
        })
        .collect()
}

/// Where a comment is, and its kind.
pub(crate) struct Span {
    pub(crate) start: usize,
    /// Past its last byte: a line comment's newline isn't in it.
    pub(crate) end: usize,
    kind: CommentKind,
}

impl Span {
    pub(crate) const fn kind(&self) -> CommentKind {
        self.kind
    }
}

/// Each comment in `bytes`, in order, as [`comments`] finds them.
pub(crate) fn spans(bytes: &[u8]) -> Vec<Span> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        at = match (bytes[at], bytes.get(at + 1)) {
            (b'/', Some(b'/')) => {
                let end = bytes[at..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(bytes.len(), |n| at + n);
                found.push(Span {
                    start: at,
                    end,
                    kind: line_kind(&bytes[at..end]),
                });
                end
            }
            (b'/', Some(b'*')) => {
                let end = block_end(bytes, at);
                found.push(Span {
                    start: at,
                    end,
                    kind: block_kind(&bytes[at..end]),
                });
                end
            }
            (b'"', _) => string_end(bytes, at + 1),
            (b'r', Some(b'"' | b'#')) if starts_token(bytes, at) => raw_string_end(bytes, at + 1),
            (b'\'', _) => char_end(bytes, at),
            _ => at + 1,
        };
    }
    found
}

/// Whether what starts at `at` starts a token: `r"…"` is a raw string, `bar"…"` isn't.
fn starts_token(bytes: &[u8], at: usize) -> bool {
    let before = at.checked_sub(1).map(|i| bytes[i]);
    // `br"…"` is a raw byte string.
    let byte_raw = before == Some(b'b') && at.checked_sub(2).is_none_or(|i| !is_ident(bytes[i]));
    byte_raw || before.is_none_or(|b| !is_ident(b))
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Past a block comment that starts at `at`; they nest.
fn block_end(bytes: &[u8], at: usize) -> usize {
    let mut depth = 0;
    let mut i = at;
    while i + 1 < bytes.len() {
        match (bytes[i], bytes[i + 1]) {
            (b'/', b'*') => {
                depth += 1;
                i += 2;
            }
            (b'*', b'/') => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    bytes.len()
}

/// Past a string whose text starts at `at`.
fn string_end(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// Past a raw string whose `#`s, or `"`, start at `at`.
fn raw_string_end(bytes: &[u8], at: usize) -> usize {
    let hashes = bytes[at..].iter().take_while(|&&b| b == b'#').count();
    let open = at + hashes;
    if bytes.get(open) != Some(&b'"') {
        return at;
    }
    let mut i = open + 1;
    while i < bytes.len() {
        if bytes[i] == b'"'
            && bytes[i + 1..]
                .iter()
                .take(hashes)
                .filter(|&&b| b == b'#')
                .count()
                == hashes
        {
            return i + 1 + hashes;
        }
        i += 1;
    }
    bytes.len()
}

/// Past a character literal at `at`, or past the `'` of a lifetime or label.
fn char_end(bytes: &[u8], at: usize) -> usize {
    match bytes.get(at + 1) {
        Some(b'\\') => bytes[at + 2..]
            .iter()
            .position(|&b| b == b'\'')
            .map_or(bytes.len(), |n| at + 3 + n),
        Some(_) => {
            // One character, which may take several bytes, then `'`: a literal.
            let width = bytes[at + 1..]
                .iter()
                .skip(1)
                .take_while(|&&b| b & 0xC0 == 0x80)
                .count()
                + 1;
            if bytes.get(at + 1 + width) == Some(&b'\'') {
                at + 2 + width
            } else {
                at + 1
            }
        }
        None => at + 1,
    }
}

fn line_kind(comment: &[u8]) -> CommentKind {
    let doc = (comment.starts_with(b"///") && !comment.starts_with(b"////"))
        || comment.starts_with(b"//!");
    if doc {
        CommentKind::Doc
    } else {
        CommentKind::Line
    }
}

fn block_kind(comment: &[u8]) -> CommentKind {
    let doc = (comment.starts_with(b"/**") && !comment.starts_with(b"/***") && comment != b"/**/")
        || comment.starts_with(b"/*!");
    if doc {
        CommentKind::Doc
    } else {
        CommentKind::Block
    }
}

#[cfg(test)]
mod tests {
    use super::comments;
    use crate::summary::{CommentKind, Placement};

    fn found(text: &str) -> Vec<(CommentKind, String, u32)> {
        comments(text)
            .into_iter()
            .map(|c| (c.kind, c.text, c.line))
            .collect()
    }

    fn placed(text: &str) -> Vec<Placement> {
        comments(text).into_iter().map(|c| c.placement).collect()
    }

    #[test]
    fn comments_are_found_past_strings_characters_and_lifetimes() {
        let text = "let s = \"// no\"; let r = r#\"/* no */\"#;\nlet c = '\"'; // yes\nfn f<'a>(x: &'a str) {} /* nested /* still */ one */\n";
        assert_eq!(
            found(text),
            [
                (CommentKind::Line, "yes".to_owned(), 2),
                (CommentKind::Block, "nested /* still */ one".to_owned(), 3),
            ]
        );
    }

    #[test]
    fn a_comment_is_placed_by_what_is_beside_it_what_runs_on_from_it_and_the_code_after_it() {
        // A paragraph runs on, and only its last line has code right after it.
        let text =
            "/// Loads the user.\n// SAFETY: checked.\n#[inline]\nfn load_user() {}\n//! Inner.\n";
        assert_eq!(
            placed(text),
            [
                Placement {
                    runs_on: true,
                    ..Placement::default()
                },
                Placement {
                    code: Some("#[inline]".to_owned()),
                    ..Placement::default()
                },
                Placement::default(),
            ]
        );
        // Code a blank line below is still the code right after it.
        assert_eq!(
            placed("let a = 1;\n\n// Loads it\nfn load() {}\n"),
            [Placement {
                code: Some("fn load() {}".to_owned()),
                ..Placement::default()
            }]
        );
        // Code beside it, before or after, is told apart from code below it.
        assert_eq!(
            placed("let a = 1; // one\nlet b = 2;\n/* two */ let c = 3;\n"),
            [
                Placement {
                    text_before: true,
                    code: Some("let b = 2;".to_owned()),
                    ..Placement::default()
                },
                Placement {
                    text_after: true,
                    ..Placement::default()
                },
            ]
        );
    }
}
