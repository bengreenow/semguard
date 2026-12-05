//! Source coordinates for diagnostics. These describe one snapshot, not a finding's identity.

use std::fmt;
use std::ops::Range;

use serde::{Deserialize, Serialize};

/// A one-based editor position; columns count UTF-16 code units, not bytes or display cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub column: u32,
}

impl fmt::Display for Position {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}", self.line, self.column)
    }
}

/// An exact half-open range and a short, single-line preview from the same source text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SourceSpan {
    pub start: Position,
    pub end: Position,
    pub snippet: String,
}

struct Mark {
    byte: usize,
    line: usize,
    column: usize,
}

/// After each newline or non-ASCII character, remember the editor position. Between
/// marks, a byte advances one column, even in a long minified line with many findings.
pub(crate) struct SourceText<'a> {
    text: &'a str,
    marks: Vec<Mark>,
}

impl<'a> SourceText<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let mut marks = vec![Mark {
            byte: 0,
            line: 1,
            column: 1,
        }];
        let mut line = 1;
        let mut column = 1;
        for (offset, ch) in text.char_indices() {
            if ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += ch.len_utf16();
                if ch.is_ascii() {
                    continue;
                }
            }
            marks.push(Mark {
                byte: offset + ch.len_utf8(),
                line,
                column,
            });
        }
        Self { text, marks }
    }

    fn position(&self, byte: usize) -> Option<Position> {
        let at = self.marks.partition_point(|mark| mark.byte <= byte);
        let mark = &self.marks[at - 1];
        Some(Position {
            line: mark.line.try_into().ok()?,
            column: (mark.column + (byte - mark.byte)).try_into().ok()?,
        })
    }

    pub(crate) fn span(&self, bytes: Range<usize>) -> Option<SourceSpan> {
        // A recovered parser node can be zero-width. Don't present it as editable code.
        if bytes.is_empty() {
            return None;
        }
        let matched = self.text.get(bytes.clone())?;
        Some(SourceSpan {
            start: self.position(bytes.start)?,
            end: self.position(bytes.end)?,
            snippet: preview(matched),
        })
    }
}

/// Never dump a whole function or let source text inject terminal controls or new lines.
fn preview(matched: &str) -> String {
    let mut out = String::new();
    for (at, ch) in matched.chars().enumerate() {
        if at == 120 || matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
            out.push('…');
            break;
        }
        match ch {
            '\t' => out.push_str("\\t"),
            c if c.is_control()
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') =>
            {
                out.extend(c.escape_unicode());
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_must_bound_source_and_previews_cannot_move_the_cursor() {
        let source = SourceText::new("🎬é\t\x1b\u{202e}x\r\nnext");
        assert!(source.span(1..5).is_none());
        assert!(source.span(0..200).is_none());
        assert!(source.span(4..4).is_none());
        let exact = source.span(4..source.text.len()).unwrap();
        assert_eq!(exact.start, Position { line: 1, column: 3 });
        assert_eq!(exact.end, Position { line: 2, column: 5 });
        assert_eq!(exact.snippet, "é\\t\\u{1b}\\u{202e}x…");
        assert_eq!(preview(&"a".repeat(121)), format!("{}…", "a".repeat(120)));
    }
}
