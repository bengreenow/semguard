//! What Swift's and C#'s extraction with tree-sitter share: parsing, where a node is,
//! and what a file's comments say (`//`, `///`, `/* */`, `/** */`).

use std::ops::Range;
use std::sync::Arc;

use anvil_graph::comments::{self, Lines};
use tree_sitter::{InputEdit, Language, Node, Parser, Point, Tree};

use crate::extract::{Extractor, Span};
use crate::frontend::Summarized;
use crate::summary::{Comment, CommentKind, FileSummary, Site};

/// `text` parsed with `language`, if tree-sitter could (it gives up only when cancelled).
pub fn parse(text: &str, language: &Language) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(language).ok()?;
    parser.parse(text, None)
}

/// `text`, parsed with `language`, summarized from its tree by `summary`.
pub fn summarize(
    text: &str,
    language: &Language,
    summary: impl FnOnce(&Tree) -> FileSummary,
) -> FileSummary {
    parse(text, language).map_or_else(FileSummary::unparsed, |tree| summary(&tree))
}

/// `text`, parsed with `language`, summarized from its tree by `summary`, returning both
/// the summary and the parsed tree for Step 3.
pub fn summarize_with_parsed(
    text: &str,
    language: &Language,
    summary: impl FnOnce(&Tree) -> FileSummary,
) -> Summarized<Parsed> {
    let Some(tree) = parse(text, language) else {
        return Summarized {
            summary: FileSummary::unparsed(),
            parsed: None,
        };
    };
    Summarized {
        summary: summary(&tree),
        parsed: Some(Parsed::new(text, tree)),
    }
}

/// `text`, parsed with `language` again from `before` ([`parse_again`]), summarized from
/// its tree by `summary`; and it, to parse it again from or emit full-AST facts.
pub fn summarize_again(
    text: &str,
    language: &Language,
    before: Option<Parsed>,
    summary: impl FnOnce(&Tree) -> FileSummary,
) -> Summarized<Parsed> {
    let Some(tree) = parse_again(text, language, before) else {
        return Summarized {
            summary: FileSummary::unparsed(),
            parsed: None,
        };
    };
    Summarized {
        summary: summary(&tree),
        parsed: Some(Parsed::new(text, tree)),
    }
}

/// Parses `text` with `language` into a [`Parsed`] for full-AST emission.
#[must_use]
pub fn parse_file(text: &str, language: &Language) -> Option<Parsed> {
    Some(Parsed::new(text, parse(text, language)?))
}

/// A file's text and its tree, as it was last parsed.
#[derive(Debug, Clone)]
pub struct Parsed {
    text: Arc<str>,
    tree: Tree,
    has_error: bool,
}

impl Parsed {
    /// `text` and `tree`, keeping whether the tree had a syntax error.
    #[must_use]
    pub fn new(text: &str, tree: Tree) -> Self {
        let has_error = tree.root_node().has_error();
        Self {
            text: Arc::from(text),
            tree,
            has_error,
        }
    }

    /// `text` and `tree`, its tree, to parse it again from; none if the tree has an error.
    #[must_use]
    pub fn of(text: &str, tree: Tree) -> Option<Self> {
        (!tree.root_node().has_error()).then(|| Self::new(text, tree))
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Whether this tree has no syntax errors and is safe for incremental reparse.
    #[must_use]
    pub fn is_reusable(&self) -> bool {
        !self.has_error
    }
}

/// `text` parsed with `language` from `before`, if there's one: its tree, edited where
/// `text` differs from its text, so tree-sitter parses again only what the edit touched.
/// It's the tree [`parse`] makes: tree-sitter recovers from an error as what it reuses lets
/// it, so a tree with one is parsed again from nothing.
pub fn parse_again(text: &str, language: &Language, before: Option<Parsed>) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(language).ok()?;
    if let Some(Parsed {
        text: was,
        mut tree,
        has_error: false,
    }) = before
    {
        tree.edit(&edit(&was, text));
        if let Some(again) = parser.parse(text, Some(&tree))
            && !again.root_node().has_error()
        {
            return Some(again);
        }
    }
    parser.parse(text, None)
}

/// Where `now` differs from `was`: one span of whole characters, from where they start
/// to differ to where they end alike.
fn edit(was_text: &str, now_text: &str) -> InputEdit {
    let (was, now) = (was_text.as_bytes(), now_text.as_bytes());
    let mut start = was.iter().zip(now).take_while(|(a, b)| a == b).count();
    let mut alike_after = was[start..]
        .iter()
        .rev()
        .zip(now[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    // Two characters that differ in a later byte start alike, and two that differ in an
    // earlier one end alike: the span takes them whole.
    while !was_text.is_char_boundary(start) {
        start -= 1;
    }
    while !was_text.is_char_boundary(was.len() - alike_after) {
        alike_after -= 1;
    }
    let (old_end, new_end) = (was.len() - alike_after, now.len() - alike_after);
    InputEdit {
        start_byte: start,
        old_end_byte: old_end,
        new_end_byte: new_end,
        start_position: point(was, start),
        old_end_position: point(was, old_end),
        new_end_position: point(now, new_end),
    }
}

/// The row and the column, in bytes, of the byte `at` of `text`.
fn point(text: &[u8], at: usize) -> Point {
    let before = &text[..at];
    let line_start = memchr::memrchr(b'\n', before).map_or(0, |newline| newline + 1);
    Point {
        row: memchr::memchr_iter(b'\n', before).count(),
        column: at - line_start,
    }
}

impl From<Node<'_>> for Span {
    fn from(node: Node<'_>) -> Self {
        let lines = node.end_position().row - node.start_position().row + 1;
        let byte = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        Self {
            line: Extractor::line(node),
            lines: u32::try_from(lines).unwrap_or(u32::MAX),
            bytes: (byte(node.start_byte()), byte(node.end_byte())),
        }
    }
}

impl<'t> Extractor<'t> {
    pub fn text_of(&self, node: Node<'_>) -> &'t str {
        &self.text[node.byte_range()]
    }

    pub fn line(node: Node<'_>) -> u32 {
        u32::try_from(node.start_position().row + 1).unwrap_or(u32::MAX)
    }

    /// The constructs `patterns` captures in `tree` (RFD0018), each in the innermost
    /// declaration around it.
    pub fn constructs(&mut self, patterns: &crate::patterns::Patterns, tree: &Tree) {
        let found = patterns.constructs(tree, self.text);
        // The declarations, outer before inner, swept with the constructs in order.
        let mut decls: Vec<usize> = (0..self.decl_bytes.len()).collect();
        decls.sort_by_key(|&d| {
            (
                self.decl_bytes[d].0,
                std::cmp::Reverse(self.decl_bytes[d].1),
            )
        });
        let mut next = decls.into_iter().peekable();
        let mut open: Vec<usize> = Vec::new();
        let base = self.summary.sites.len();
        let index = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        for construct in found {
            let at = u32::try_from(construct.node.start_byte()).unwrap_or(u32::MAX);
            while let Some(&d) = next.peek().filter(|&&d| self.decl_bytes[d].0 <= at) {
                open.push(d);
                next.next();
            }
            open.retain(|&d| at < self.decl_bytes[d].1);
            let scope = open.last().map(|&d| index(d));
            self.summary.sites.push(Site {
                scope,
                kind: construct.kind.to_owned(),
                line: Self::line(construct.node),
                parts: construct.parts,
                outer: construct.outer.map(|outer| index(base + outer)),
            });
        }
    }

    /// The summary, with the comments `tree` has (nodes of a kind in `kinds`) and where
    /// it first fails to parse.
    pub fn finish_tree(self, tree: &Tree, kinds: &[&str]) -> FileSummary {
        let root = tree.root_node();
        let mut spans = Vec::new();
        let mut error = None;
        collect(root, kinds, &mut spans, &mut error);
        let comments = file_comments(self.text, &spans);
        self.finish(
            comments,
            error.map(|line| format!("doesn't parse at line {line}")),
        )
    }
}

/// Comment nodes, in order, and the line of the first error, by an explicit stack: a
/// tree can be deeper than a thread's stack.
fn collect(root: Node<'_>, kinds: &[&str], spans: &mut Vec<Range<usize>>, error: &mut Option<u32>) {
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if kinds.contains(&node.kind()) {
            spans.push(node.byte_range());
        } else if error.is_none() && node.is_error() {
            // A missing node isn't a failure: tree-sitter-swift parses `()` with a
            // zero-width one.
            *error = Some(Extractor::line(node));
        }
        let descend = node.has_error() || node.child_count() > 0;
        if descend && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

/// What each comment of `text` at `spans` says.
fn file_comments(text: &str, spans: &[Range<usize>]) -> Vec<Comment> {
    let lines = Lines::of(text);
    spans
        .iter()
        .enumerate()
        .map(|(at, span)| {
            let written = &text[span.clone()];
            let kind = kind_of(written);
            Comment {
                kind,
                text: comments::text(written),
                line: lines.line_of(span.start),
                placement: comments::placement(text, spans, at),
            }
        })
        .collect()
}

/// `///` and `/** */` are documentation in Swift and C#.
fn kind_of(comment: &str) -> CommentKind {
    let doc_line = comment.starts_with("///") && !comment.starts_with("////");
    let doc_block = comment.starts_with("/**") && !comment.starts_with("/***") && comment != "/**/";
    if doc_line || doc_block {
        CommentKind::Doc
    } else if comment.starts_with("/*") {
        CommentKind::Block
    } else {
        CommentKind::Line
    }
}

/// How many arguments the call `call` is given: the named nodes of its `arguments`, but
/// comments.
pub fn arguments(call: Node<'_>) -> u32 {
    let Some(list) = call.child_by_field_name("arguments") else {
        return 0;
    };
    let mut cursor = list.walk();
    let given = list
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .count();
    u32::try_from(given).unwrap_or(u32::MAX)
}

/// Each named child of `node`, with the field it's in.
pub fn fields(node: Node<'_>) -> Vec<(Option<&'static str>, Node<'_>)> {
    let mut cursor = node.walk();
    let mut found = Vec::new();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named() {
                found.push((cursor.field_name(), child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    found
}

/// Each child of `node`, named or not.
pub fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

/// `text`'s tree as `language` parses it, a node a line, each with its field and line:
/// to see what a grammar names what.
#[must_use]
pub fn outline(text: &str, language: &Language) -> String {
    let mut out = String::new();
    if let Some(tree) = parse(text, language) {
        outline_node(&mut out, tree.root_node(), text, 0, None);
    }
    out
}

fn outline_node(out: &mut String, node: Node<'_>, text: &str, depth: usize, field: Option<&str>) {
    use std::fmt::Write as _;
    let snippet: String = text[node.byte_range()].chars().take(40).collect();
    let field = field.map_or_else(String::new, |field| format!("{field}: "));
    let _ = writeln!(
        out,
        "{}{field}{} [{}] {:?}",
        "  ".repeat(depth),
        node.kind(),
        node.start_position().row + 1,
        snippet.replace('\n', " ")
    );
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            if cursor.node().is_named() {
                outline_node(out, cursor.node(), text, depth + 1, cursor.field_name());
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every node of `tree`, in order: its kind, bytes, and where it starts and ends.
    fn nodes(tree: &Tree) -> Vec<String> {
        let mut nodes = Vec::new();
        let mut cursor = tree.walk();
        loop {
            let node = cursor.node();
            nodes.push(format!(
                "{} {:?} {:?}-{:?}",
                node.kind(),
                node.byte_range(),
                node.start_position(),
                node.end_position()
            ));
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return nodes;
                }
            }
        }
    }

    /// The edit from `was` to `now`: its bytes, and the rows and columns they're at.
    fn edited(was: &str, now: &str) -> [(usize, usize, usize); 3] {
        let edit = edit(was, now);
        let at = |byte, point: Point| (byte, point.row, point.column);
        [
            at(edit.start_byte, edit.start_position),
            at(edit.old_end_byte, edit.old_end_position),
            at(edit.new_end_byte, edit.new_end_position),
        ]
    }

    #[test]
    fn an_edit_spans_from_where_two_texts_start_to_differ_to_where_they_end_alike() {
        // Columns are in bytes: "é" takes two.
        assert_eq!(
            edited("a\né = 1;\n", "a\né = 21;\n"),
            [(7, 1, 5), (7, 1, 5), (8, 1, 6)],
            "inserted after a character of two bytes"
        );
        assert_eq!(
            edited("a\nbc\nd\n", "a\nd\n"),
            [(2, 1, 0), (5, 2, 0), (2, 1, 0)],
            "a line removed"
        );
        assert_eq!(
            edited("x = 1;\n", "x = {\n  2\n};\n"),
            [(4, 0, 4), (5, 0, 5), (11, 2, 1)],
            "replaced by lines"
        );
        assert_eq!(
            edited("ab\n", "ab\ncd\n"),
            [(3, 1, 0), (3, 1, 0), (6, 2, 0)],
            "appended"
        );
        assert_eq!(
            edited("same\n", "same\n"),
            [(5, 1, 0), (5, 1, 0), (5, 1, 0)],
            "no edit"
        );
        // "é" and "è" start with the same byte, "é" and "ũ" end with the same one.
        assert_eq!(
            edited("aé\n", "aè\n"),
            [(1, 0, 1), (3, 0, 3), (3, 0, 3)],
            "a character for one that starts alike"
        );
        assert_eq!(
            edited("aé\n", "aũ\n"),
            [(1, 0, 1), (3, 0, 3), (3, 0, 3)],
            "a character for one that ends alike"
        );
    }

    #[test]
    fn a_tree_with_an_error_is_not_kept_to_parse_again_from() {
        let language: Language = tree_sitter_java::LANGUAGE.into();
        let broken = "class Shop { void close( }\n";
        let tree = parse(broken, &language).expect("parses");
        assert!(tree.root_node().has_error());
        assert!(Parsed::of(broken, tree).is_none());
    }

    #[test]
    fn a_text_parsed_again_from_its_last_tree_has_the_tree_it_has_parsed_from_nothing() {
        let language: Language = tree_sitter_java::LANGUAGE.into();
        let was = "class Shop {\n  int count() { return 1; }\n  // é, ü\n  String s = \"ü\"; int k = 1;\n  void close() {}\n}\n";
        let edits = [
            // Appended, inserted in a line, removed over lines, and after a character
            // of two bytes, on the line after it and on its own.
            format!("{was}class Other {{}}\n"),
            was.replace("return 1;", "int n = 2;\n    return n;"),
            was.replace("  int count() { return 1; }\n  // é", "  // é"),
            was.replace("ü\n  void", "ü\n  private void"),
            was.replace("é, ü", "é, ü, ö"),
            // A character of two bytes for one of one, before code on the same line.
            was.replace("\"ü\"; int", "\"u\"; int"),
        ];
        for now in edits {
            let before = Parsed::of(was, parse(was, &language).expect("parses"));
            assert!(before.is_some(), "{was}");
            let again = parse_again(&now, &language, before).expect("parses");
            assert!(!again.root_node().has_error(), "{now}");
            let fresh = parse(&now, &language).expect("parses");
            assert_eq!(nodes(&again), nodes(&fresh), "{now}");
        }
    }
}
