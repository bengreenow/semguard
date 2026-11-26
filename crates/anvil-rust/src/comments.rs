//! A file's comments, which `syn` drops: found by scanning its text, past strings,
//! raw strings, characters and lifetimes, so a `//` inside a string isn't one.

use std::sync::Arc;

use anvil_graph::{Atoms, FactSet, FactValue};

use crate::summary::{Comment, CommentKind};

/// `rust:comment(C, Kind, Text, File, Line)`, `rust:comment_word(C, Word)` and
/// `rust:comment_code_word(C, Word)` of the file at `path`, as `ts:comment` and its words
/// are: `C` is the file and the comment's place in it (`src/lib.rs~c3`).
#[must_use]
pub fn facts(path: &str, comments: &[Comment]) -> FactSet {
    let file: Arc<str> = path.into();
    let mut atoms = Atoms::default();
    let mut facts = FactSet::new();
    for (n, comment) in comments.iter().enumerate() {
        let id: FactValue = FactValue::Str(format!("{file}~c{n}").into());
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
        for word in comment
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
    let starts = line_starts(text);
    spans
        .iter()
        .map(|span| Comment {
            kind: span.kind,
            text: content(&text[span.start..span.end], span.kind),
            line: line_of(&starts, span.start),
            code: code_led(text, &spans, span),
        })
        .collect()
}

/// Where a comment is, and its kind.
struct Span {
    start: usize,
    end: usize,
    kind: CommentKind,
}

fn spans(bytes: &[u8]) -> Vec<Span> {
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

/// A comment's text: without its delimiters, nor a block's leading `*`s, trimmed.
fn content(comment: &str, kind: CommentKind) -> String {
    let block = comment.starts_with("/*");
    let inner = if block {
        comment
            .trim_start_matches("/*")
            .trim_start_matches(['*', '!'])
            .trim_end_matches("*/")
    } else {
        let inner = comment.trim_start_matches("//");
        if kind == CommentKind::Doc {
            &inner[1..]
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

/// Where each line of `text` starts.
fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

/// The line `at` is on, given where lines start.
fn line_of(starts: &[usize], at: usize) -> u32 {
    u32::try_from(starts.partition_point(|&start| start <= at)).unwrap_or(u32::MAX)
}

/// The first line of the code `span` leads, if it's on lines of its own, with no other
/// comment right above or below it: nothing but whitespace before it on its line, nor
/// between it and the comment before it or the code after it, and the code on a later
/// line. A paragraph of `//` lines is several comments, the last of which would say
/// little alone: none leads code.
fn code_led(text: &str, spans: &[Span], span: &Span) -> Option<String> {
    let previous = spans
        .iter()
        .take_while(|other| other.end <= span.start)
        .last();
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
    let at = span.end + rest.len() - rest.trim_start().len();
    if spans.iter().any(|other| other.start == at) {
        return None;
    }
    let rest = &text[at..];
    let first = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let later = text[span.end..at].contains('\n');
    (later && !first.trim().is_empty()).then(|| first.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::comments;
    use crate::summary::CommentKind;

    fn found(text: &str) -> Vec<(CommentKind, String, u32, Option<String>)> {
        comments(text)
            .into_iter()
            .map(|c| (c.kind, c.text, c.line, c.code))
            .collect()
    }

    #[test]
    fn comments_are_found_past_strings_characters_and_lifetimes() {
        let text = "let s = \"// no\"; let r = r#\"/* no */\"#;\nlet c = '\"'; // yes\nfn f<'a>(x: &'a str) {} /* nested /* still */ one */\n";
        assert_eq!(
            found(text),
            [
                (CommentKind::Line, "yes".to_owned(), 2, None),
                (
                    CommentKind::Block,
                    "nested /* still */ one".to_owned(),
                    3,
                    None
                ),
            ]
        );
    }

    #[test]
    fn only_a_comment_alone_on_its_lines_leads_the_code_after_it() {
        // Two comments in a row: neither leads the code.
        let text =
            "/// Loads the user.\n// SAFETY: checked.\n#[inline]\nfn load_user() {}\n//! Inner.\n";
        assert_eq!(
            found(text),
            [
                (CommentKind::Doc, "Loads the user.".to_owned(), 1, None),
                (CommentKind::Line, "SAFETY: checked.".to_owned(), 2, None),
                (CommentKind::Doc, "Inner.".to_owned(), 5, None),
            ]
        );
        assert_eq!(
            found("let a = 1;\n\n// Loads it\nfn load() {}\n"),
            [(
                CommentKind::Line,
                "Loads it".to_owned(),
                3,
                Some("fn load() {}".to_owned())
            )]
        );
    }
}
