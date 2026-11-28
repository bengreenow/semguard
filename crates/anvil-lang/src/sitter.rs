//! What Swift's and C#'s extraction with tree-sitter share: parsing, where a node is,
//! and what a file's comments say (`//`, `///`, `/* */`, `/** */`).

use std::ops::Range;

use anvil_graph::comments::{self, Lines};
use tree_sitter::{Language, Node, Parser, Tree};

use crate::extract::{Extractor, Span};
use crate::summary::{Comment, CommentKind, FileSummary};

/// `text` parsed with `language`, if tree-sitter could (it gives up only when cancelled).
pub fn parse(text: &str, language: &Language) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(language).ok()?;
    parser.parse(text, None)
}

impl From<Node<'_>> for Span {
    fn from(node: Node<'_>) -> Self {
        let lines = node.end_position().row - node.start_position().row + 1;
        Self {
            line: Extractor::line(node),
            lines: u32::try_from(lines).unwrap_or(u32::MAX),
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
                code: comments::code_led(text, spans, at),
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
