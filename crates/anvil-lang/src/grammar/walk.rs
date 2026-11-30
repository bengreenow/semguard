//! A walk of a file's tree: each declaration's nesting, its comments and its first
//! error, found by the kinds of its nodes.

use std::ops::Range;

use rustc_hash::FxHashMap;
use tree_sitter::{Language, Node, Tree, TreeCursor};

use crate::extract::Span;

/// Which kinds of node nest control flow, and which are comments, by kind id. A node's
/// kind id is a field of it; its kind as text is a lookup in the grammar's names, and
/// then a comparison with each name looked for.
#[derive(Debug, Default)]
pub(super) struct Kinds {
    nests: Vec<bool>,
    comments: Vec<bool>,
    /// The names they're of, which a debug build checks each node's kind against.
    names: Names,
}

#[derive(Debug, Default)]
struct Names {
    nests: &'static [&'static str],
    comments: &'static [&'static str],
}

impl Kinds {
    pub(super) fn new(
        language: &Language,
        nests: &'static [&'static str],
        comments: &'static [&'static str],
    ) -> Self {
        let named = |names: &[&str]| -> Vec<bool> {
            (0..language.node_kind_count())
                .map(|id| {
                    u16::try_from(id)
                        .ok()
                        .and_then(|id| language.node_kind_for_id(id))
                        .is_some_and(|kind| names.contains(&kind))
                })
                .collect()
        };
        Self {
            nests: named(nests),
            comments: named(comments),
            names: Names { nests, comments },
        }
    }

    fn nests(&self, node: Node<'_>) -> bool {
        self.nests
            .get(usize::from(node.kind_id()))
            .copied()
            .unwrap_or(false)
    }

    fn is_comment(&self, node: Node<'_>) -> bool {
        self.comments
            .get(usize::from(node.kind_id()))
            .copied()
            .unwrap_or(false)
    }
}

/// What a walk of the tree finds.
pub(super) struct Walked {
    /// Each declaration's nesting.
    pub(super) nesting: Vec<u32>,
    pub(super) comments: Vec<Range<usize>>,
    pub(super) error: Option<u32>,
}

/// Walks `tree` once, by an explicit stack (a tree can be deeper than a thread's stack):
/// each declaration's nesting, the comments and the first error.
pub(super) fn walk(
    tree: &Tree,
    defs: impl ExactSizeIterator<Item = Range<usize>>,
    kinds: &Kinds,
) -> Walked {
    let mut walked = Walked {
        nesting: vec![0; defs.len()],
        comments: Vec::new(),
        error: None,
    };
    let at: FxHashMap<(usize, usize), usize> = defs
        .enumerate()
        .map(|(ix, range)| ((range.start, range.end), ix))
        .collect();
    // A tree without an error has no node to look for one in.
    let mut errors = tree.root_node().has_error();
    // Each declaration open, and how deep its control flow is where the walk is.
    let mut frames: Vec<(Option<usize>, u32)> = vec![(None, 0)];
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut cursor = tree.root_node().walk();
    loop {
        let node = cursor.node();
        let decl = at.get(&(node.start_byte(), node.end_byte())).copied();
        if let Some(decl) = decl {
            frames.push((Some(decl), 0));
        }
        debug_assert_eq!(kinds.nests(node), kinds.names.nests.contains(&node.kind()));
        // `else if` is as deep as its `if`.
        let nests = kinds.nests(node) && !is_else_if(&cursor, node, open.last());
        if nests {
            let frame = frames.last_mut().expect("the file's frame is never left");
            frame.1 += 1;
            if let Some(decl) = frame.0 {
                walked.nesting[decl] = walked.nesting[decl].max(frame.1);
            }
        }
        debug_assert_eq!(
            kinds.is_comment(node),
            kinds.names.comments.contains(&node.kind())
        );
        if kinds.is_comment(node) {
            walked.comments.push(node.byte_range());
        } else if errors && node.is_error() {
            walked.error = Some(Span::from(node).line);
            errors = false;
        }
        open.push(Open {
            node,
            opened: decl.is_some(),
            nested: nests,
        });
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            let closed = open.pop().expect("a node is open");
            if closed.nested {
                frames.last_mut().expect("the file's frame is never left").1 -= 1;
            }
            if closed.opened {
                frames.pop();
            }
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return walked;
            }
        }
    }
}

/// A node the walk is in.
struct Open<'t> {
    node: Node<'t>,
    /// Whether it's a declaration's.
    opened: bool,
    /// Whether it nests control flow.
    nested: bool,
}

/// Whether `node`, where `cursor` is, in `parent`, is an `else if`: its parent's
/// `alternative`, of its parent's kind.
fn is_else_if(cursor: &TreeCursor<'_>, node: Node<'_>, parent: Option<&Open<'_>>) -> bool {
    cursor.field_name() == Some("alternative")
        && parent.is_some_and(|parent| parent.node.kind() == node.kind())
}
