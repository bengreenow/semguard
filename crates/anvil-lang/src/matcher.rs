//! Spike: a `sites.scm` matched without tree-sitter's query compiler, which analyses each
//! pattern against the grammar's parse tables (60 to 90 ms for Swift's and C#'s). RFD0018
//! leaves a construct query only shapes: node kinds, fields, anchors, wildcards and
//! captures, which one walk of the tree matches.

use rustc_hash::FxHashMap;
use tree_sitter::{Language, Node, Tree};

use crate::constructs::{Construct, part};

#[derive(Debug, Clone)]
enum Kind {
    /// `(kind ...)`: a named node of that kind.
    Named(u16),
    /// `"!"`: an anonymous node of that kind.
    Anonymous(u16),
    /// `(_)`.
    AnyNamed,
    /// `_`.
    Any,
}

#[derive(Debug, Clone)]
struct Pattern {
    kinds: Vec<Kind>,
    children: Vec<Child>,
    /// `.` after its last child: that one is the last named child.
    last: bool,
    captures: Vec<u16>,
}

#[derive(Debug, Clone)]
struct Child {
    field: Option<std::num::NonZeroU16>,
    /// `.` before it: it's the first named child, or right after the one before.
    anchored: bool,
    pattern: Pattern,
}

/// The patterns of a query, and their captures' names.
pub struct Patterns {
    patterns: Vec<Pattern>,
    names: Vec<String>,
    /// By the kind id of a pattern's root: the patterns it may start.
    by_kind: FxHashMap<u16, Vec<usize>>,
    any: Vec<usize>,
}

#[derive(Debug)]
pub struct Unparsed(pub String);

impl Patterns {
    /// # Errors
    /// If `source` uses what this matcher doesn't: quantifiers, alternations, predicates.
    pub fn parse(language: &Language, source: &str) -> Result<Self, Unparsed> {
        let mut parser = Parser {
            text: source.as_bytes(),
            at: 0,
            language,
            names: Vec::new(),
        };
        let mut patterns = Vec::new();
        loop {
            parser.skip();
            if parser.at >= parser.text.len() {
                break;
            }
            patterns.push(parser.pattern()?);
        }
        let mut by_kind: FxHashMap<u16, Vec<usize>> = FxHashMap::default();
        let mut any = Vec::new();
        for (at, p) in patterns.iter().enumerate() {
            for kind in &p.kinds {
                match kind {
                    Kind::Named(id) | Kind::Anonymous(id) => by_kind.entry(*id).or_default().push(at),
                    Kind::AnyNamed | Kind::Any => any.push(at),
                }
            }
        }
        Ok(Self {
            patterns,
            names: parser.names,
            by_kind,
            any,
        })
    }

    /// Its constructs in `tree`, as [`crate::constructs::constructs`] finds them.
    #[must_use]
    pub fn constructs<'p, 't>(&'p self, tree: &'t Tree, text: &str) -> Vec<Construct<'p>>
    where
        't: 'p,
    {
        let mut found: Vec<Construct<'p>> = Vec::new();
        let mut index: FxHashMap<(&str, usize), usize> = FxHashMap::default();
        let mut cursor = tree.walk();
        let mut captured: Vec<(u16, Node<'t>)> = Vec::new();
        loop {
            let node = cursor.node();
            let candidates = self.by_kind.get(&node.kind_id()).into_iter().flatten().chain(&self.any);
            for &p in candidates {
                let mut each = |captures: &[(u16, Node<'t>)]| {
                    for &(site, site_node) in captures {
                        let Some(kind) = self.names[site as usize].strip_prefix("site.") else {
                            continue;
                        };
                        let at = *index.entry((kind, site_node.id())).or_insert_with(|| {
                            found.push(Construct {
                                kind,
                                node: site_node,
                                parts: Vec::new(),
                                outer: None,
                            });
                            found.len() - 1
                        });
                        for &(capture, node) in captures {
                            let Some((of, role)) = self.names[capture as usize].split_once('.') else {
                                continue;
                            };
                            if of == kind {
                                let part = part(role, node, text);
                                if !found[at].parts.contains(&part) {
                                    found[at].parts.push(part);
                                }
                            }
                        }
                    }
                };
                captured.clear();
                matches(&self.patterns[p], node, &mut captured, &mut each);
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    crate::constructs::nest(&mut found);
                    return found;
                }
            }
        }
    }
}

fn kind_matches(kind: &Kind, node: Node<'_>) -> bool {
    match kind {
        Kind::Named(id) => node.is_named() && node.kind_id() == *id,
        Kind::Anonymous(id) => !node.is_named() && node.kind_id() == *id,
        // tree-sitter's `(_)` isn't a parse error.
        Kind::AnyNamed => node.is_named() && !node.is_error(),
        Kind::Any => true,
    }
}

/// Calls `each` with the captures of every way `pattern` matches at `node`.
fn matches<'t>(
    pattern: &Pattern,
    node: Node<'t>,
    captured: &mut Vec<(u16, Node<'t>)>,
    each: &mut dyn FnMut(&[(u16, Node<'t>)]),
) {
    if !pattern.kinds.iter().any(|k| kind_matches(k, node)) {
        return;
    }
    let mark = captured.len();
    captured.extend(pattern.captures.iter().map(|&c| (c, node)));
    if pattern.children.is_empty() {
        each(captured);
    } else {
        // Its children, with the field each is in; comments aren't children to anchors.
        let mut kids: Vec<(Node<'t>, Option<std::num::NonZeroU16>)> = Vec::new();
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                kids.push((cursor.node(), cursor.field_id()));
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        children(pattern, &kids, 0, None, captured, each);
    }
    captured.truncate(mark);
}

/// Matches `pattern`'s children from its `next`th on, after the kid at `after`.
fn children<'t>(
    pattern: &Pattern,
    kids: &[(Node<'t>, Option<std::num::NonZeroU16>)],
    next: usize,
    after: Option<usize>,
    captured: &mut Vec<(u16, Node<'t>)>,
    each: &mut dyn FnMut(&[(u16, Node<'t>)]),
) {
    let Some(child) = pattern.children.get(next) else {
        if pattern.last {
            let last_named = kids.iter().rposition(|(k, _)| k.is_named() && !k.is_extra());
            if after != last_named {
                return;
            }
        }
        each(captured);
        return;
    };
    let start = after.map_or(0, |a| a + 1);
    for at in start..kids.len() {
        let (kid, field) = kids[at];
        if child.anchored {
            // The first named kid after `after`: an anonymous one or a comment between is fine.
            let first_named = (start..kids.len()).find(|&i| kids[i].0.is_named() && !kids[i].0.is_extra());
            if Some(at) != first_named {
                continue;
            }
        }
        if let Some(f) = child.field
            && field != Some(f)
        {
            continue;
        }
        let mut sub = |c: &[(u16, Node<'t>)]| {
            let mut c = c.to_vec();
            children(pattern, kids, next + 1, Some(at), &mut c, each);
        };
        matches(&child.pattern, kid, captured, &mut sub);
    }
}

struct Parser<'s> {
    text: &'s [u8],
    at: usize,
    language: &'s Language,
    names: Vec<String>,
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self.at < self.text.len() {
            match self.text[self.at] {
                b' ' | b'\t' | b'\n' | b'\r' => self.at += 1,
                b';' => {
                    while self.at < self.text.len() && self.text[self.at] != b'\n' {
                        self.at += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.text.get(self.at).copied()
    }

    fn ident(&mut self) -> String {
        let start = self.at;
        while self.at < self.text.len()
            && (self.text[self.at].is_ascii_alphanumeric() || matches!(self.text[self.at], b'_' | b'.' | b'-'))
        {
            self.at += 1;
        }
        String::from_utf8_lossy(&self.text[start..self.at]).into_owned()
    }

    fn fail(&self, what: &str) -> Unparsed {
        Unparsed(format!("{what} at byte {}", self.at))
    }

    fn pattern(&mut self) -> Result<Pattern, Unparsed> {
        let kinds;
        let mut children = Vec::new();
        let mut last = false;
        match self.peek() {
            Some(b'(') => {
                self.at += 1;
                self.skip();
                let name = self.ident();
                kinds = if name == "_" {
                    vec![Kind::AnyNamed]
                } else {
                    self.named(&name)?
                };
                let mut anchored = false;
                loop {
                    match self.peek() {
                        Some(b')') => {
                            self.at += 1;
                            break;
                        }
                        Some(b'.') => {
                            self.at += 1;
                            anchored = true;
                            if self.peek() == Some(b')') {
                                last = true;
                            }
                        }
                        Some(b'#' | b'!') => return Err(self.fail("unsupported")),
                        Some(c) if c.is_ascii_alphabetic() => {
                            let save = self.at;
                            let field = self.ident();
                            if self.peek() == Some(b':') {
                                self.at += 1;
                                let id = self
                                    .language
                                    .field_id_for_name(&field)
                                    .ok_or_else(|| self.fail(&format!("no field {field}")))?;
                                children.push(Child {
                                    field: Some(id),
                                    anchored,
                                    pattern: self.pattern()?,
                                });
                            } else {
                                self.at = save;
                                return Err(self.fail("a bare word"));
                            }
                            anchored = false;
                        }
                        Some(_) => {
                            children.push(Child {
                                field: None,
                                anchored,
                                pattern: self.pattern()?,
                            });
                            anchored = false;
                        }
                        None => return Err(self.fail("unclosed")),
                    }
                }
            }
            Some(b'"') => {
                self.at += 1;
                let start = self.at;
                while self.at < self.text.len() && self.text[self.at] != b'"' {
                    self.at += 1;
                }
                let name = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
                self.at += 1;
                let id = self.language.id_for_node_kind(&name, false);
                if id == 0 {
                    return Err(self.fail(&format!("no anonymous node {name}")));
                }
                kinds = vec![Kind::Anonymous(id)];
            }
            Some(b'_') => {
                self.at += 1;
                kinds = vec![Kind::Any];
            }
            Some(b'[') => {
                // `[(a) (b)]`: one of some kinds, each without children or captures.
                self.at += 1;
                let mut any = Vec::new();
                while self.peek() != Some(b']') {
                    let one = self.pattern()?;
                    if !one.children.is_empty() || !one.captures.is_empty() {
                        return Err(self.fail("an alternation of more than kinds"));
                    }
                    any.extend(one.kinds);
                }
                self.at += 1;
                kinds = any;
            }
            _ => return Err(self.fail("a pattern")),
        }
        if matches!(self.peek(), Some(b'*' | b'+' | b'?')) {
            return Err(self.fail("a quantifier"));
        }
        let mut captures = Vec::new();
        while self.peek() == Some(b'@') {
            self.at += 1;
            let name = self.ident();
            let id = self.names.iter().position(|n| *n == name).unwrap_or_else(|| {
                self.names.push(name);
                self.names.len() - 1
            });
            captures.push(u16::try_from(id).expect("fewer than 2^16 captures"));
        }
        Ok(Pattern {
            kinds,
            children,
            last,
            captures,
        })
    }

    /// A named kind's ids: a supertype, or a kind aliased under the name, matches each.
    fn named(&self, name: &str) -> Result<Vec<Kind>, Unparsed> {
        let mut kinds: Vec<Kind> = (0..self.language.node_kind_count())
            .filter_map(|id| u16::try_from(id).ok())
            .filter(|&id| {
                self.language.node_kind_is_named(id) && self.language.node_kind_for_id(id) == Some(name)
            })
            .map(Kind::Named)
            .collect();
        for &supertype in self.language.supertypes() {
            if self.language.node_kind_for_id(supertype) == Some(name) {
                kinds.extend(self.language.subtypes_for_supertype(supertype).iter().map(|&id| Kind::Named(id)));
            }
        }
        if kinds.is_empty() {
            return Err(self.fail(&format!("no node {name}")));
        }
        Ok(kinds)
    }
}
