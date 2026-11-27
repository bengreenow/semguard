//! What Swift's and C#'s extraction share: the walk's state (the declaration it's in, how
//! deep its control flow nests, which names are its locals) and what a file's comments
//! say.

use std::ops::Range;

use anvil_graph::comments::{self, Lines};
use rustc_hash::FxHashSet;
use tree_sitter::{Language, Node, Parser, Tree};

use crate::summary::{
    Comment, CommentKind, Decl, DeclIx, DeclKind, FileSummary, Import, MemberCall, NameRef,
    NameUse, Param, Site, Unknown,
};

/// Past this depth a file's tree isn't looked in: generated code can nest an expression
/// deeper than a thread's stack allows walking.
const DEEPEST: u32 = 1_000;

/// `text` parsed with `language`, if tree-sitter could (it gives up only when cancelled).
pub fn parse(text: &str, language: &Language) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(language).ok()?;
    parser.parse(text, None)
}

/// What the names a declaration's body binds are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binds {
    /// A type's: its members, declared.
    Members,
    /// A body that runs (a function's, a property's accessors): its locals.
    Locals,
}

/// A declaration being walked: what it nests and the locals it binds.
struct Frame {
    decl: Option<DeclIx>,
    depth: u32,
    /// Whether its body runs (a function's, a property's accessors): names it binds are
    /// locals, not members.
    runs: bool,
    locals: FxHashSet<String>,
}

/// A summary being made, and where the walk is.
pub struct Extractor<'t> {
    pub text: &'t str,
    pub summary: FileSummary,
    frames: Vec<Frame>,
    /// The C# namespace the walk is in.
    pub namespace: Option<String>,
    /// The callees of the calls whose arguments the walk is in, innermost last.
    pub inside_calls: Vec<String>,
    depth: u32,
}

impl<'t> Extractor<'t> {
    pub fn new(text: &'t str) -> Self {
        Self {
            text,
            summary: FileSummary::default(),
            frames: vec![Frame {
                decl: None,
                depth: 0,
                runs: false,
                locals: FxHashSet::default(),
            }],
            namespace: None,
            inside_calls: Vec::new(),
            depth: 0,
        }
    }

    pub fn text_of(&self, node: Node<'_>) -> &'t str {
        &self.text[node.byte_range()]
    }

    pub fn line(node: Node<'_>) -> u32 {
        u32::try_from(node.start_position().row + 1).unwrap_or(u32::MAX)
    }

    /// The declaration the walk is in.
    pub fn scope(&self) -> Option<DeclIx> {
        self.frame().decl
    }

    fn frame(&self) -> &Frame {
        self.frames.last().expect("the file's frame is never left")
    }

    fn frame_mut(&mut self) -> &mut Frame {
        self.frames
            .last_mut()
            .expect("the file's frame is never left")
    }

    /// Whether the walk is in a body that runs, where a binding is a local.
    pub fn in_body(&self) -> bool {
        self.frame().runs
    }

    /// The kind of the declaration the walk is in.
    pub fn scope_kind(&self) -> Option<DeclKind> {
        self.scope()
            .map(|decl| self.summary.decls[decl as usize].kind)
    }

    /// Declares `name` at `node`, in the declaration the walk is in.
    pub fn declare(&mut self, kind: DeclKind, name: &str, node: Node<'_>) -> DeclIx {
        let ix = DeclIx::try_from(self.summary.decls.len()).unwrap_or(DeclIx::MAX);
        let lines = node.end_position().row - node.start_position().row + 1;
        let top = self.scope().is_none();
        self.summary.decls.push(Decl {
            kind,
            name: name.to_owned(),
            parent: self.scope(),
            namespace: self.namespace.clone().filter(|_| top),
            line: Self::line(node),
            lines: u32::try_from(lines).unwrap_or(u32::MAX),
            nesting: 0,
            modifiers: Vec::new(),
            params: Vec::new(),
            returns: None,
        });
        ix
    }

    pub fn decl_mut(&mut self, decl: DeclIx) -> &mut Decl {
        &mut self.summary.decls[decl as usize]
    }

    /// Walks what `walk` walks inside `decl`, whose names are `binds`.
    pub fn inside(&mut self, decl: DeclIx, binds: Binds, walk: impl FnOnce(&mut Self)) {
        self.frames.push(Frame {
            decl: Some(decl),
            depth: 0,
            runs: binds == Binds::Locals,
            locals: FxHashSet::default(),
        });
        walk(self);
        self.frames.pop();
    }

    /// Walks what `walk` walks one level of control flow deeper.
    pub fn nested(&mut self, walk: impl FnOnce(&mut Self)) {
        let frame = self.frame_mut();
        frame.depth += 1;
        let (depth, decl) = (frame.depth, frame.decl);
        if let Some(decl) = decl {
            let nesting = &mut self.decl_mut(decl).nesting;
            *nesting = (*nesting).max(depth);
        }
        walk(self);
        self.frame_mut().depth -= 1;
    }

    /// Whether the walk may look below this depth; the caller walks a child only then,
    /// and calls [`Self::up`] after.
    pub fn down(&mut self) -> bool {
        if self.depth >= DEEPEST {
            return false;
        }
        self.depth += 1;
        true
    }

    pub fn up(&mut self) {
        self.depth -= 1;
    }

    /// Binds `name` as a local of the body the walk is in.
    pub fn bind(&mut self, name: &str) {
        if self.in_body() {
            self.frame_mut().locals.insert(name.to_owned());
        }
    }

    /// Whether `name` is a local or a parameter of a body the walk is in.
    pub fn is_local(&self, name: &str) -> bool {
        self.frames
            .iter()
            .rev()
            .take_while(|frame| frame.runs)
            .any(|frame| frame.locals.contains(name))
    }

    pub fn param(&mut self, decl: DeclIx, name: &str, ty: &str) {
        self.decl_mut(decl).params.push(Param {
            name: name.to_owned(),
            ty: squash(ty),
        });
        self.frame_mut().locals.insert(name.to_owned());
    }

    pub fn name_ref(&mut self, path: Vec<String>, kind: NameUse, unknown: Unknown, node: Node<'_>) {
        if path.is_empty() || path.iter().any(String::is_empty) {
            return;
        }
        self.summary.refs.push(NameRef {
            scope: self.scope(),
            path,
            kind,
            unknown,
            line: Self::line(node),
        });
    }

    pub fn member_call(&mut self, name: &str, node: Node<'_>) {
        self.summary.calls.push(MemberCall {
            scope: self.scope(),
            name: name.to_owned(),
            line: Self::line(node),
        });
    }

    /// A call of `callee`, as written: `print`, `Greeter.shared.say`, `self.save`, or
    /// `.save` on a value that isn't a name.
    pub fn callee(&mut self, callee: String, node: Node<'_>) {
        self.summary.callees.push(crate::summary::Callee {
            scope: self.scope(),
            callee,
            line: Self::line(node),
        });
    }

    /// An argument of a call of `callee` labeled or named `label`.
    pub fn argument(&mut self, callee: &str, label: &str, node: Node<'_>) {
        self.summary.arguments.push(crate::summary::Argument {
            scope: self.scope(),
            callee: callee.to_owned(),
            label: label.to_owned(),
            line: Self::line(node),
        });
    }

    /// Whether the walk is in the arguments of a call of one of `callees`.
    pub fn is_inside_call(&self, callees: &[&str]) -> bool {
        self.inside_calls
            .iter()
            .any(|callee| callees.contains(&callee.as_str()))
    }

    pub fn site(&mut self, kind: &str, node: Node<'_>) {
        self.summary.sites.push(Site {
            scope: self.scope(),
            kind: kind.to_owned(),
            line: Self::line(node),
        });
    }

    pub fn import(&mut self, import: Import) {
        self.summary.imports.push(import);
    }

    /// The summary, with the comments `tree` has (nodes of a kind in `kinds`) and where
    /// it first fails to parse.
    pub fn finish(mut self, tree: &Tree, kinds: &[&str]) -> FileSummary {
        let root = tree.root_node();
        let mut spans = Vec::new();
        let mut error = None;
        collect(root, kinds, &mut spans, &mut error);
        self.summary.comments = file_comments(self.text, &spans);
        self.summary.error = error.map(|line| format!("doesn't parse at line {line}"));
        self.summary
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

/// `text` with its runs of whitespace one space: a type written over lines is one name.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `name` is written as a type's is: `User`, not `user`.
pub fn is_capitalized(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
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
