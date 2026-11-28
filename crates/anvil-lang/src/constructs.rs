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
    pub parts: Vec<Part>,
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

/// Each construct `query` captures in `tree`, in the order they're written: one per
/// kind and node, with the parts of every match of it.
pub fn constructs<'t>(query: &'t Query, tree: &'t Tree, text: &str) -> Vec<Construct<'t>> {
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
                (of == kind).then(|| part(role, capture.node, text))
            });
            let at = *index.entry((kind, site.node.id())).or_insert_with(|| {
                found.push(Construct {
                    kind,
                    node: site.node,
                    parts: Vec::new(),
                });
                found.len() - 1
            });
            let construct = &mut found[at];
            for part in parts {
                if !construct.parts.contains(&part) {
                    construct.parts.push(part);
                }
            }
        }
    }
    found.sort_by_key(|c| c.node.start_byte());
    found
}

/// `node` as the part `role` of a construct.
#[must_use]
pub fn part(role: &str, node: Node<'_>, text: &str) -> Part {
    let one_line = node.start_position().row == node.end_position().row;
    Part {
        role: role.to_owned(),
        node: node.kind().to_owned(),
        text: if one_line {
            squash(&text[node.byte_range()])
        } else {
            String::new()
        },
        children: u32::try_from(node.named_child_count()).unwrap_or(u32::MAX),
    }
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use tree_sitter::Query;

    use super::{check, constructs};

    fn java() -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    #[test]
    fn a_query_that_judges_text_is_refused() {
        let judges = "; a name\n((identifier) @site.name\n  (#eq? @site.name \"main\"))";
        assert_eq!(check(judges).map_err(|e| e.line), Err(3));
        let describes = "; (#eq? in a comment)\n(identifier) @site.name ; \"(#x\"\n";
        assert_eq!(check(describes), Ok(()));
    }

    #[test]
    fn a_construct_has_the_parts_of_its_kind_once_each() {
        let query = Query::new(
            &java(),
            "(catch_clause (catch_formal_parameter (catch_type (type_identifier) @catch.type) name: (identifier) @catch.name) body: (block) @catch.body) @site.catch",
        )
        .expect("compiles");
        let text = "class A { void f() { try { g(); } catch (IOException | Error e) {\n} } }";
        let tree = crate::sitter::parse(text, &java()).expect("parses");
        let found = constructs(&query, &tree, text);
        assert_eq!(found.len(), 1);
        let parts: Vec<_> = found[0]
            .parts
            .iter()
            .map(|p| (p.role.as_str(), p.text.as_str(), p.children))
            .collect();
        assert_eq!(
            parts,
            [
                ("type", "IOException", 0),
                ("name", "e", 0),
                ("body", "", 0),
                ("type", "Error", 0),
            ]
        );
    }
}
