//! A walk of a file's tree: its comments and its first error, found by the kinds of its
//! nodes.

use std::ops::Range;

use tree_sitter::{Language, Node, Tree};

use crate::extract::Span;

/// Which kinds of node are comments, by kind id. A node's kind id is a field of it; its
/// kind as text is a lookup in the grammar's names, and then a comparison with each name
/// looked for.
#[derive(Debug, Default)]
pub(super) struct Kinds {
    comments: Vec<bool>,
    /// The names they're of, which a debug build checks each node's kind against.
    names: &'static [&'static str],
}

impl Kinds {
    pub(super) fn new(language: &Language, comments: &'static [&'static str]) -> Self {
        Self {
            comments: (0..language.node_kind_count())
                .map(|id| {
                    u16::try_from(id)
                        .ok()
                        .and_then(|id| language.node_kind_for_id(id))
                        .is_some_and(|kind| comments.contains(&kind))
                })
                .collect(),
            names: comments,
        }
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
    pub(super) comments: Vec<Range<usize>>,
    pub(super) error: Option<u32>,
}

/// Walks `tree` once, by its cursor (a tree can be deeper than a thread's stack): the
/// comments and the first error.
pub(super) fn walk(tree: &Tree, kinds: &Kinds) -> Walked {
    let mut walked = Walked {
        comments: Vec::new(),
        error: None,
    };
    // A tree without an error has no node to look for one in.
    let mut errors = tree.root_node().has_error();
    let mut cursor = tree.root_node().walk();
    loop {
        let node = cursor.node();
        debug_assert_eq!(kinds.is_comment(node), kinds.names.contains(&node.kind()));
        if kinds.is_comment(node) {
            walked.comments.push(node.byte_range());
        } else if errors && node.is_error() {
            walked.error = Some(Span::from(node).line);
            errors = false;
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return walked;
            }
        }
    }
}
