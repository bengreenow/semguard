//! A language's constructs, as its `sites.scm` captures them (RFD0018).
//!
//! `@site.<kind>` is a construct, `@<kind>.<role>` each of its parts; captures named
//! `_...` only shape a pattern. A query says what's written and never judges it: it
//! constrains the tree's shape (node kinds, fields) and never its text, so it has no
//! predicates ([`check`]). What's too broad, empty or allowed is a rule's to say.

use rustc_hash::FxHashMap;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Query, QueryCursor, Tree};

use crate::summary::Part;

/// A construct a query captured: its kind, its node, and its parts.
#[derive(Debug, Clone)]
pub struct Construct<'t> {
    pub kind: &'t str,
    pub node: Node<'t>,
    /// In the order they're written ([`nest`]), whichever engine read them.
    pub parts: Vec<Part>,
    /// Where each of `parts` starts.
    pub starts: Vec<usize>,
    /// The innermost construct around it, by its index among them.
    pub outer: Option<usize>,
}

impl Construct<'_> {
    /// Adds `part`, written at `start`, unless it has it.
    pub fn add_part(&mut self, part: Part, start: usize) {
        if !self.parts.contains(&part) {
            self.parts.push(part);
            self.starts.push(start);
        }
    }
}

/// Where a `sites.scm` judges what it reads: a line with a predicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judges {
    pub line: usize,
}

impl std::fmt::Display for Judges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "line {} has a predicate: a query constrains a tree's shape, a rule judges its text (RFD0018)",
            self.line
        )
    }
}

/// Whether the query `source` only describes: it has no predicate (`#eq?`, `#match?`,
/// `#any-of?`, or any other), outside its comments and strings.
///
/// # Errors
///
/// The first line with one.
pub fn check(source: &str) -> Result<(), Judges> {
    for (at, line) in source.lines().enumerate() {
        let mut quoted = false;
        let mut escaped = false;
        let mut open = false;
        for c in line.chars() {
            match (quoted, escaped, c) {
                (true, false, '\\') => escaped = true,
                (true, false, '"') => quoted = false,
                (true, _, _) => escaped = false,
                (false, _, ';') => break,
                (false, _, '"') => quoted = true,
                (false, _, '#') if open => return Err(Judges { line: at + 1 }),
                _ => {}
            }
            open = !quoted && c == '(';
        }
    }
    Ok(())
}

/// Each construct tree-sitter's `query` captures in `tree`, in the order they're written:
/// one per kind and node, with the parts of every match of it. It's the reference anvil's
/// own `patterns::Patterns`, which reads `sites.scm`, is tested against (`oracle`).
pub fn by_query<'t>(query: &'t Query, tree: &'t Tree, text: &str) -> Vec<Construct<'t>> {
    let names = query.capture_names();
    let mut found: Vec<Construct<'t>> = Vec::new();
    let mut index: FxHashMap<(&str, usize), usize> = FxHashMap::default();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), text.as_bytes());
    while let Some(matched) = matches.next() {
        for site in matched.captures {
            let Some(kind) = names[site.index as usize].strip_prefix("site.") else {
                continue;
            };
            let parts = matched.captures.iter().filter_map(|capture| {
                let (of, role) = names[capture.index as usize].split_once('.')?;
                (of == kind).then(|| (part(role, capture.node, text), capture.node.start_byte()))
            });
            let at = *index.entry((kind, site.node.id())).or_insert_with(|| {
                found.push(Construct {
                    kind,
                    node: site.node,
                    parts: Vec::new(),
                    starts: Vec::new(),
                    outer: None,
                });
                found.len() - 1
            });
            for (part, start) in parts {
                found[at].add_part(part, start);
            }
        }
    }
    nest(&mut found);
    found
}

/// Puts `found` outer before inner (by where they start, then the longest first), in
/// each the innermost one around it, and each one's parts in the order they're written
/// (then by role): what an engine matched first says nothing.
pub fn nest(found: &mut [Construct<'_>]) {
    for construct in found.iter_mut() {
        let mut order: Vec<usize> = (0..construct.parts.len()).collect();
        order.sort_by(|&a, &b| {
            (construct.starts[a], &construct.parts[a].role)
                .cmp(&(construct.starts[b], &construct.parts[b].role))
        });
        construct.parts = order
            .iter()
            .map(|&at| construct.parts[at].clone())
            .collect();
        construct.starts = order.iter().map(|&at| construct.starts[at]).collect();
    }
    found.sort_by(|a, b| {
        let key = |c: &Construct<'_>| (c.node.start_byte(), std::cmp::Reverse(c.node.end_byte()));
        key(a).cmp(&key(b)).then_with(|| a.kind.cmp(b.kind))
    });
    let mut open: Vec<usize> = Vec::new();
    for at in 0..found.len() {
        let range = found[at].node.byte_range();
        while let Some(&top) = open.last() {
            let around = found[top].node.byte_range();
            if around.start <= range.start && range.end <= around.end {
                break;
            }
            open.pop();
        }
        found[at].outer = open.last().copied();
        open.push(at);
    }
}

/// `node` as the part `role` of a construct.
#[must_use]
pub fn part(role: &str, node: Node<'_>, text: &str) -> Part {
    // A directive's node ends with its line's end: it's still on one line.
    let written = text[node.byte_range()].trim_end();
    Part {
        role: role.to_owned(),
        node: node.kind().to_owned(),
        text: if written.contains('\n') {
            String::new()
        } else {
            squash(written)
        },
        children: u32::try_from(held(node)).unwrap_or(u32::MAX),
    }
}

/// How many named nodes `node` holds, but comments.
fn held(node: Node<'_>) -> usize {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .count()
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn a_query_that_judges_text_is_refused() {
        let judges = "; a name\n((identifier) @site.name\n  (#eq? @site.name \"main\"))";
        assert_eq!(check(judges).map_err(|e| e.line), Err(3));
        let describes = "; (#eq? in a comment)\n(identifier) @site.name ; \"(#x\"\n";
        assert_eq!(check(describes), Ok(()));
    }
}
