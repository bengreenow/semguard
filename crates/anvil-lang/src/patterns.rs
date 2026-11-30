//! A `sites.scm`, compiled by anvil and matched in one walk of a tree (RFD0019).
//!
//! tree-sitter's own query compiler analyses each pattern against the grammar's parse
//! tables: 60 ms for Swift's `sites.scm` and 90 ms for C#'s, paid by every process that
//! reads one of their files. A construct query only constrains shapes (RFD0018), which
//! needs none of that analysis, so anvil compiles it itself, in well under a
//! millisecond. What it supports is what a shape is:
//!
//! - `(kind ...)`: a named node of that kind, or of a kind its supertype `kind` names;
//! - `"text"`: an anonymous node; `(_)`: any named node but a parse error; `_`: any node;
//! - `[(a) (b)]`: one of a few kinds;
//! - `field: pattern`: a child in that field; `!field`: a node without one;
//! - `.`: the first or the last named child, or the next one;
//! - `@name`: a capture.
//!
//! Predicates, quantifiers, and alternations of more than kinds are refused when the
//! query compiles. Each grammar crate's tests compare what it finds with what
//! tree-sitter's `Query` finds, over the crate's samples and its pack's fixture
//! ([`crate::oracle`]).

use std::num::NonZeroU16;

use rustc_hash::FxHashMap;
use tree_sitter::{Language, Node, Tree};

use crate::constructs::{self, Construct};

/// A compiled query: its patterns, the names of their captures, and which patterns may
/// start at a node of each kind.
#[derive(Debug)]
pub struct Patterns {
    each: Vec<Pattern>,
    captures: Vec<String>,
    by_kind: FxHashMap<u16, Vec<usize>>,
    /// Patterns whose root is `(_)` or `_`: they may start anywhere.
    anywhere: Vec<usize>,
}

/// One pattern: what its node is, the children it has, and what it captures.
#[derive(Debug)]
struct Pattern {
    /// The kinds its node may be: one, or a supertype's, or an alternation's.
    kinds: Vec<Kind>,
    children: Vec<Child>,
    /// Fields its node has no child in: `!type_arguments`.
    without: Vec<NonZeroU16>,
    /// `.` after its last child: that child is the last named one.
    last_anchored: bool,
    captures: Vec<u16>,
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Named(u16),
    Anonymous(u16),
    /// `(_)`.
    AnyNamed,
    /// `_`.
    Any,
}

impl Kind {
    fn admits(self, node: Node<'_>) -> bool {
        match self {
            Self::Named(id) => node.is_named() && node.kind_id() == id,
            Self::Anonymous(id) => !node.is_named() && node.kind_id() == id,
            // tree-sitter's `(_)` isn't a parse error.
            Self::AnyNamed => node.is_named() && !node.is_error(),
            Self::Any => true,
        }
    }
}

/// A child a pattern requires.
#[derive(Debug)]
struct Child {
    field: Option<NonZeroU16>,
    /// `.` before it: the first named child, or the named one right after the last.
    anchored: bool,
    pattern: Pattern,
}

/// Why a query doesn't compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError {
    pub line: usize,
    pub column: usize,
    pub reason: String,
}

impl std::fmt::Display for PatternError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line, self.column, self.reason
        )
    }
}

impl std::error::Error for PatternError {}

impl Patterns {
    /// The query `source`, for `language`.
    ///
    /// # Errors
    ///
    /// If it judges text ([`constructs::check`]), uses what a shape doesn't, or names a
    /// node kind or a field `language` doesn't have.
    pub fn compile(language: &Language, source: &str) -> Result<Self, PatternError> {
        if let Err(judges) = constructs::check(source) {
            return Err(PatternError {
                line: judges.line,
                column: 1,
                reason: judges.to_string(),
            });
        }
        let mut parser = Parser {
            source,
            at: 0,
            language,
            captures: Vec::new(),
        };
        let mut patterns = Vec::new();
        while parser.peek().is_some() {
            patterns.push(parser.pattern()?);
        }
        let mut by_kind: FxHashMap<u16, Vec<usize>> = FxHashMap::default();
        let mut anywhere = Vec::new();
        for (at, pattern) in patterns.iter().enumerate() {
            for kind in &pattern.kinds {
                match kind {
                    Kind::Named(id) | Kind::Anonymous(id) => {
                        by_kind.entry(*id).or_default().push(at);
                    }
                    Kind::AnyNamed | Kind::Any => anywhere.push(at),
                }
            }
        }
        for starting in by_kind.values_mut() {
            starting.dedup();
        }
        Ok(Self {
            each: patterns,
            captures: parser.captures,
            by_kind,
            anywhere,
        })
    }

    /// Each construct it captures in `tree`, as [`crate::constructs::by_query`] finds
    /// them: one per kind and node, with the parts of every match of it, outer before
    /// inner, each in the innermost one around it.
    #[must_use]
    pub fn constructs<'t>(&'t self, tree: &'t Tree, text: &str) -> Vec<Construct<'t>> {
        let mut found = Found {
            constructs: Vec::new(),
            index: FxHashMap::default(),
        };
        let mut scratch = Scratch::default();
        let mut cursor = tree.walk();
        'walk: loop {
            let node = cursor.node();
            let starting = self
                .by_kind
                .get(&node.kind_id())
                .map_or(&[][..], Vec::as_slice);
            for &at in starting.iter().chain(&self.anywhere) {
                scratch.captured.clear();
                self.each[at].matches(node, &mut scratch, &mut |scratch| {
                    found.add(&self.captures, &scratch.captured, text);
                });
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break 'walk;
                }
            }
        }
        let mut constructs = found.constructs;
        constructs::nest(&mut constructs);
        constructs
    }
}

/// The `sites.scm` `source` of `language`, compiled.
///
/// # Panics
///
/// If it doesn't compile, or judges text ([`constructs::check`]): a crate's tests compile
/// its queries.
#[must_use]
pub fn compile(language: &Language, source: &str) -> Patterns {
    Patterns::compile(language, source).unwrap_or_else(|e| panic!("sites.scm doesn't compile: {e}"))
}

/// A capture: the node, by the index of the capture's name.
#[derive(Clone, Copy)]
struct Captured<'t> {
    name: u16,
    node: Node<'t>,
}

/// A child of a node, and the field it's in.
#[derive(Clone, Copy)]
struct Kid<'t> {
    node: Node<'t>,
    field: Option<NonZeroU16>,
}

/// What a match in progress writes: what it captured so far, and lists of children no
/// pattern reads anymore, to fill again rather than allocate.
#[derive(Default)]
struct Scratch<'t> {
    captured: Vec<Captured<'t>>,
    spare: Vec<Vec<Kid<'t>>>,
}

impl<'t> Scratch<'t> {
    fn kids(&mut self, node: Node<'t>) -> Vec<Kid<'t>> {
        let mut kids = self.spare.pop().unwrap_or_default();
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                kids.push(Kid {
                    node: cursor.node(),
                    field: cursor.field_id(),
                });
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        kids
    }

    fn spare(&mut self, mut kids: Vec<Kid<'t>>) {
        kids.clear();
        self.spare.push(kids);
    }
}

/// The constructs found so far, and where each kind and node's is.
struct Found<'t> {
    constructs: Vec<Construct<'t>>,
    index: FxHashMap<Site<'t>, usize>,
}

/// A construct: its kind, and its node's id.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Site<'t> {
    kind: &'t str,
    node: usize,
}

impl<'t> Found<'t> {
    /// The constructs one match captures (`@site.<kind>`), with their parts
    /// (`@<kind>.<role>`) in it.
    fn add(&mut self, names: &'t [String], captured: &[Captured<'t>], text: &str) {
        for &Captured { name, node } in captured {
            let Some(kind) = names[usize::from(name)].strip_prefix("site.") else {
                continue;
            };
            let site = Site {
                kind,
                node: node.id(),
            };
            let at = *self.index.entry(site).or_insert_with(|| {
                self.constructs.push(Construct {
                    kind,
                    node,
                    parts: Vec::new(),
                    starts: Vec::new(),
                    outer: None,
                });
                self.constructs.len() - 1
            });
            for &Captured {
                name,
                node: part_node,
            } in captured
            {
                let Some((of, role)) = names[usize::from(name)].split_once('.') else {
                    continue;
                };
                if of != kind {
                    continue;
                }
                let part = constructs::part(role, part_node, text);
                self.constructs[at].add_part(part, part_node.start_byte());
            }
        }
    }
}

impl Pattern {
    /// Calls `then` with the captures of each way it matches at `node`, after those in
    /// `scratch.captured`. Each call may push more and must truncate back to what it was
    /// given; this leaves them as it found them too.
    fn matches<'t>(
        &self,
        node: Node<'t>,
        scratch: &mut Scratch<'t>,
        then: &mut dyn FnMut(&mut Scratch<'t>),
    ) {
        if !self.kinds.iter().any(|kind| kind.admits(node)) {
            return;
        }
        if self
            .without
            .iter()
            .any(|field| node.child_by_field_id(field.get()).is_some())
        {
            return;
        }
        // A child in a field needs a child there: cheaper to ask than to read them all,
        // which `(_ type: (identifier))` would at every node.
        if self.children.iter().any(|child| {
            child
                .field
                .is_some_and(|field| node.child_by_field_id(field.get()).is_none())
        }) {
            return;
        }
        let mark = scratch.captured.len();
        scratch
            .captured
            .extend(self.captures.iter().map(|&name| Captured { name, node }));
        if self.children.is_empty() {
            then(scratch);
        } else {
            let kids = scratch.kids(node);
            self.children_from(&kids, 0, None, scratch, then);
            scratch.spare(kids);
        }
        scratch.captured.truncate(mark);
    }

    /// Matches its children from the `next`th on, each after the kid at `after`.
    fn children_from<'t>(
        &self,
        kids: &[Kid<'t>],
        next: usize,
        after: Option<usize>,
        scratch: &mut Scratch<'t>,
        then: &mut dyn FnMut(&mut Scratch<'t>),
    ) {
        let Some(child) = self.children.get(next) else {
            if !self.last_anchored || after == last_named(kids) {
                then(scratch);
            }
            return;
        };
        let from = after.map_or(0, |at| at + 1);
        let candidates = if child.anchored {
            let first = first_named_from(kids, from);
            first.map_or(0..0, |at| at..at + 1)
        } else {
            from..kids.len()
        };
        for at in candidates {
            let kid = kids[at];
            if child.field.is_some() && kid.field != child.field {
                continue;
            }
            child.pattern.matches(kid.node, scratch, &mut |scratch| {
                self.children_from(kids, next + 1, Some(at), scratch, then);
            });
        }
    }
}

/// A named child an anchor sees: comments and other extras aren't.
fn anchors(node: Node<'_>) -> bool {
    node.is_named() && !node.is_extra()
}

fn first_named_from(kids: &[Kid<'_>], from: usize) -> Option<usize> {
    (from..kids.len()).find(|&at| anchors(kids[at].node))
}

fn last_named(kids: &[Kid<'_>]) -> Option<usize> {
    kids.iter().rposition(|kid| anchors(kid.node))
}

/// Reads a query's source.
struct Parser<'s> {
    source: &'s str,
    at: usize,
    language: &'s Language,
    captures: Vec<String>,
}

impl Parser<'_> {
    /// The next character that isn't whitespace or in a comment.
    fn peek(&mut self) -> Option<u8> {
        let bytes = self.source.as_bytes();
        while let Some(&byte) = bytes.get(self.at) {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' => self.at += 1,
                b';' => {
                    while bytes.get(self.at).is_some_and(|&byte| byte != b'\n') {
                        self.at += 1;
                    }
                }
                _ => return Some(byte),
            }
        }
        None
    }

    fn bump(&mut self) {
        self.at += 1;
    }

    fn error(&self, reason: impl Into<String>) -> PatternError {
        let before = &self.source[..self.at.min(self.source.len())];
        PatternError {
            line: before.matches('\n').count() + 1,
            column: before.len() - before.rfind('\n').map_or(0, |newline| newline + 1) + 1,
            reason: reason.into(),
        }
    }

    /// A name: a node kind, a field, or a capture's.
    fn name(&mut self) -> &str {
        let start = self.at;
        let bytes = self.source.as_bytes();
        while bytes
            .get(self.at)
            .is_some_and(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        {
            self.at += 1;
        }
        &self.source[start..self.at]
    }

    fn pattern(&mut self) -> Result<Pattern, PatternError> {
        let mut pattern = Pattern {
            kinds: Vec::new(),
            children: Vec::new(),
            without: Vec::new(),
            last_anchored: false,
            captures: Vec::new(),
        };
        match self.peek() {
            Some(b'(') => {
                self.bump();
                self.peek();
                let kind = self.name().to_owned();
                pattern.kinds = if kind == "_" {
                    vec![Kind::AnyNamed]
                } else {
                    self.named(&kind)?
                };
                self.children(&mut pattern)?;
            }
            Some(b'"') => {
                self.bump();
                let start = self.at;
                let Some(length) = self.source[start..].find('"') else {
                    return Err(self.error("a string that isn't closed"));
                };
                let text = &self.source[start..start + length];
                self.at = start + length + 1;
                let id = self.language.id_for_node_kind(text, false);
                if id == 0 {
                    return Err(self.error(format!("no anonymous node `{text}`")));
                }
                pattern.kinds = vec![Kind::Anonymous(id)];
            }
            Some(b'[') => {
                self.bump();
                while self.peek() != Some(b']') {
                    if self.peek().is_none() {
                        return Err(self.error("an alternation that isn't closed"));
                    }
                    let one = self.pattern()?;
                    if !one.children.is_empty()
                        || !one.without.is_empty()
                        || !one.captures.is_empty()
                    {
                        return Err(self.error("an alternation of more than kinds"));
                    }
                    pattern.kinds.extend(one.kinds);
                }
                self.bump();
            }
            Some(b'_') => {
                self.bump();
                pattern.kinds = vec![Kind::Any];
            }
            _ => return Err(self.error("a pattern was expected")),
        }
        if matches!(self.peek(), Some(b'*' | b'+' | b'?')) {
            return Err(self.error("a quantifier: a construct is one node"));
        }
        while self.peek() == Some(b'@') {
            self.bump();
            let name = self.name().to_owned();
            let index = self
                .captures
                .iter()
                .position(|known| *known == name)
                .unwrap_or_else(|| {
                    self.captures.push(name);
                    self.captures.len() - 1
                });
            pattern
                .captures
                .push(u16::try_from(index).map_err(|_| self.error("too many captures"))?);
        }
        Ok(pattern)
    }

    /// The children, negated fields and anchors of a `(kind ...)`, through its `)`.
    fn children(&mut self, pattern: &mut Pattern) -> Result<(), PatternError> {
        let mut anchored = false;
        loop {
            match self.peek() {
                None => return Err(self.error("a pattern that isn't closed")),
                Some(b')') => {
                    self.bump();
                    pattern.last_anchored = anchored;
                    return Ok(());
                }
                Some(b'.') => {
                    self.bump();
                    anchored = true;
                }
                Some(b'!') => {
                    self.bump();
                    let field = self.name().to_owned();
                    pattern.without.push(self.field(&field)?);
                }
                Some(byte) if byte.is_ascii_alphabetic() => {
                    let field = self.name().to_owned();
                    if self.peek() != Some(b':') {
                        return Err(self.error(format!("`{field}` isn't a pattern")));
                    }
                    self.bump();
                    let field = self.field(&field)?;
                    pattern.children.push(Child {
                        field: Some(field),
                        anchored,
                        pattern: self.pattern()?,
                    });
                    anchored = false;
                }
                Some(_) => {
                    pattern.children.push(Child {
                        field: None,
                        anchored,
                        pattern: self.pattern()?,
                    });
                    anchored = false;
                }
            }
        }
    }

    fn field(&self, name: &str) -> Result<NonZeroU16, PatternError> {
        self.language
            .field_id_for_name(name)
            .ok_or_else(|| self.error(format!("no field `{name}`")))
    }

    /// The kinds `name` is: those named so, and the subtypes of a supertype named so.
    fn named(&self, name: &str) -> Result<Vec<Kind>, PatternError> {
        let language = self.language;
        let mut kinds: Vec<Kind> = (0..language.node_kind_count())
            .filter_map(|id| u16::try_from(id).ok())
            .filter(|&id| {
                language.node_kind_is_named(id) && language.node_kind_for_id(id) == Some(name)
            })
            .map(Kind::Named)
            .collect();
        for &supertype in language.supertypes() {
            if language.node_kind_for_id(supertype) == Some(name) {
                kinds.extend(
                    language
                        .subtypes_for_supertype(supertype)
                        .iter()
                        .map(|&id| Kind::Named(id)),
                );
            }
        }
        if kinds.is_empty() {
            return Err(self.error(format!("no node `{name}`")));
        }
        Ok(kinds)
    }
}

#[cfg(test)]
mod tests {
    use super::Patterns;

    fn java() -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    fn parse(text: &str) -> tree_sitter::Tree {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&java()).expect("a grammar");
        parser.parse(text, None).expect("parses")
    }

    #[test]
    fn a_query_that_judges_or_counts_does_not_compile() {
        let judges = "((identifier) @site.name (#eq? @site.name \"main\"))";
        assert_eq!(
            Patterns::compile(&java(), judges)
                .map(|_| ())
                .map_err(|e| e.line),
            Err(1)
        );
        let counts = "(block (expression_statement)* @site.statements)";
        let refused = Patterns::compile(&java(), counts).map(|_| ()).unwrap_err();
        assert!(refused.reason.contains("quantifier"), "{refused}");
        let unknown = Patterns::compile(&java(), "(no_such_node) @site.x")
            .map(|_| ())
            .unwrap_err();
        assert_eq!(
            (unknown.line, unknown.reason.as_str()),
            (1, "no node `no_such_node`")
        );
    }

    #[test]
    fn anchors_fields_and_negated_fields_shape_a_match() {
        let source = "; the first named argument\n\
            (argument_list . (_) @site.first)\n\
            (method_invocation !object name: (identifier) @site.bare)";
        let patterns = Patterns::compile(&java(), source).expect("compiles");
        let text = "class A { void f() { g(/* c */ x, y); this.h(z); } }";
        let tree = parse(text);
        let found: Vec<(&str, &str)> = patterns
            .constructs(&tree, text)
            .iter()
            .map(|c| (c.kind, &text[c.node.byte_range()]))
            .collect();
        assert_eq!(found, [("bare", "g"), ("first", "x"), ("first", "z")]);
    }
}
