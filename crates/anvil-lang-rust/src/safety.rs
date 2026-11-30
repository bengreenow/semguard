//! Which comments may say why `unsafe` code is sound, as clippy's `undocumented_unsafe_blocks`
//! reads them. It reads lines, not tokens: the comments right above the line an `unsafe` is
//! on, and right above the line its statement starts on (clippy's
//! `accept-comment-above-statement`), past blank lines and one-line attributes
//! (`accept-comment-above-attributes`). Right above is a run of line comments, a block
//! comment with nothing after it, or the first comment after code on the line above. None
//! on the line a function starts on or above it lead a block in it, nor any on the line the
//! item before an `unsafe impl` ends on or above it. The comment a block opens with leads it
//! too.
//!
//! An expression is part of a statement up to the first block, match arm, struct field,
//! macro call or type it is in. A statement of its own counts from its first token, but not
//! one that branches (`if`, `match`, `while`) or ends in `?` or `.await`, which the compiler
//! makes a `match` of; an assignment counts from its `=`. What a macro expands to decides
//! whether clippy reads above it, and anvil can't see that, so in a macro's arguments, and
//! in the tokens of a `macro_rules!` or of a call that don't parse, only the comments right
//! above the line an `unsafe` is on count, and in a `macro_rules!` none on its first line or
//! above. Unlike clippy, the comments above a statement's or item's first attribute lead it
//! even when an attribute takes more than one line.

use proc_macro2::Span;
use syn::{Expr, Item};

use crate::summary::{Comment, FileSummary, Part};
use crate::syntax::squash;

/// Where a statement or item starts, without its attributes and with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Statement {
    starts: usize,
    attributes: Option<usize>,
}

impl Statement {
    /// A `let`'s.
    pub fn of_let(local: &syn::Local) -> Self {
        Self::of_item(&local.attrs, local.let_token.span)
    }

    /// An item's, or an `unsafe impl`'s, whose first token after its attributes is
    /// `keyword`.
    pub fn of_item(attrs: &[syn::Attribute], keyword: Span) -> Self {
        Self {
            starts: start(keyword),
            attributes: attrs.first().map(|attr| start(attr.pound_token.span)),
        }
    }

    /// An expression's of its own: a statement's, a block's last, an arm's, its guard's or a
    /// struct field's; none if it branches.
    pub fn of_expr(expr: &Expr) -> Option<Self> {
        let mut outer = expr;
        while let Expr::Paren(syn::ExprParen { expr, .. })
        | Expr::Group(syn::ExprGroup { expr, .. }) = outer
        {
            outer = expr;
        }
        match outer {
            Expr::If(_) | Expr::Match(_) | Expr::While(_) | Expr::Try(_) | Expr::Await(_) => None,
            _ => Some(Self {
                starts: start(first_token(expr)),
                attributes: None,
            }),
        }
    }

    /// An assignment's, wherever it is: clippy reads above the line of the first `=` around
    /// a block.
    pub fn of_assignment(assignment: &syn::ExprAssign) -> Self {
        Self {
            starts: start(assignment.eq_token.spans[0]),
            attributes: None,
        }
    }

    fn starts(self) -> impl Iterator<Item = usize> {
        std::iter::once(self.starts).chain(self.attributes)
    }
}

/// How far up the comments that lead `unsafe` code may be: below a floor's line.
#[derive(Debug, Clone, Copy, Default)]
pub struct Floors {
    /// A block's: where the function, `impl` or `trait` it's in starts.
    blocks: Option<usize>,
    /// An item's: where the item before it ends, or where the module or block it's in
    /// starts.
    items: Option<usize>,
}

impl Floors {
    /// In the function, `impl` or `trait` that starts at `start`.
    #[must_use]
    pub fn within(self, starts: Span) -> Self {
        Self {
            blocks: Some(start(starts)),
            ..self
        }
    }

    /// At the first item of the module that starts at `starts`, or of a file.
    #[must_use]
    pub fn module(starts: Option<Span>) -> Self {
        Self {
            blocks: None,
            items: starts.map(start),
        }
    }

    /// At the item after `item`, in the same module.
    #[must_use]
    pub fn after(self, item: &syn::Item) -> Self {
        Self {
            items: item_end(item).map(start).or(self.items),
            ..self
        }
    }

    /// In what the `macro_rules!` that starts at `starts` expands to.
    #[must_use]
    pub fn macro_rules(starts: Span) -> Self {
        Self {
            blocks: Some(start(starts)),
            items: Some(start(starts)),
        }
    }

    /// In the block that opens at `brace`.
    #[must_use]
    pub fn block(self, brace: Span) -> Self {
        Self {
            items: Some(start(brace)),
            ..self
        }
    }
}

/// An `unsafe` block or `unsafe impl`: its construct, and where the comments that may say
/// why it's sound are.
#[derive(Debug)]
pub struct Unsafe {
    site: u32,
    /// The tokens whose lines the comments right above lead it: its `unsafe`, and its
    /// statement's first token and attributes.
    anchors: Vec<usize>,
    /// None on this one's line or above lead it.
    floor: Option<usize>,
    /// Just past a block's `{`: the comment there opens it.
    opens: Option<usize>,
}

impl Unsafe {
    /// The block `site`, `block`, in `statement`'s expression if it's in one.
    pub fn block(
        site: u32,
        block: &syn::ExprUnsafe,
        statement: Option<Statement>,
        floors: Floors,
    ) -> Self {
        let mut anchors = vec![start(block.unsafe_token.span)];
        for at in statement.into_iter().flat_map(Statement::starts) {
            if !anchors.contains(&at) {
                anchors.push(at);
            }
        }
        Self {
            site,
            anchors,
            floor: floors.blocks,
            opens: Some(block.block.brace_token.span.open().byte_range().end),
        }
    }

    /// The block or `unsafe impl` `site` in a macro's tokens, whose `unsafe` is `token` and
    /// whose `{` is `brace` if it's a block. What the macro makes of it is unknown, so only
    /// the comments right above its line or opening it lead it.
    pub fn in_tokens(site: u32, token: Span, brace: Option<Span>, floors: Floors) -> Self {
        Self {
            site,
            anchors: vec![start(token)],
            floor: if brace.is_some() {
                floors.blocks
            } else {
                floors.items
            },
            opens: brace.map(|brace| brace.byte_range().end),
        }
    }

    /// The `unsafe impl` `site`, whose `unsafe` is `token`, with `attrs`.
    pub fn item(site: u32, token: Span, attrs: &[syn::Attribute], floors: Floors) -> Self {
        Self {
            site,
            anchors: Statement::of_item(attrs, token).starts().collect(),
            floor: floors.items,
            opens: None,
        }
    }
}

/// Gives each of `unsafe_code` the comments that may say why it's sound as parts: each line
/// of those right above it as a `comment`, and, whole, the one after code on the line above
/// as its `trailing` and the one a block opens with as its `opening`.
pub fn leading_comments(summary: &mut FileSummary, text: &str, unsafe_code: &[Unsafe]) {
    if unsafe_code.is_empty() {
        return;
    }
    let source = Source::new(text);
    for code in unsafe_code {
        let above = code
            .anchors
            .iter()
            .flat_map(|&at| source.above(at, code.floor));
        let opening = code.opens.and_then(|opens| source.opening(opens));
        let mut found: Vec<Leading> = Vec::new();
        for leading in above.chain(opening) {
            if !found.contains(&leading) {
                found.push(leading);
            }
        }
        let parts: Vec<Part> = found
            .iter()
            .flat_map(|leading| leading.parts(&summary.comments))
            .collect();
        summary.syntax[code.site as usize].parts.extend(parts);
    }
}

/// Where a comment that may lead `unsafe` code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Right above: in a run of line comments, or a block comment with nothing after it.
    Above,
    /// The first after code on the line right above.
    Trailing,
    /// The first in the block.
    Opening,
}

impl Place {
    fn role(self) -> &'static str {
        match self {
            Self::Above => "comment",
            Self::Trailing => "trailing",
            Self::Opening => "opening",
        }
    }
}

/// A comment, by its place in the file's comments, and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Leading {
    comment: usize,
    place: Place,
}

impl Leading {
    fn parts(self, comments: &[Comment]) -> Vec<Part> {
        let text = &comments[self.comment].text;
        match self.place {
            Place::Above => text
                .lines()
                .map(|line| part(self.place.role(), squash(line)))
                .collect(),
            Place::Trailing | Place::Opening => vec![part(self.place.role(), squash(text))],
        }
    }
}

/// A file's text, where its lines start, and its comments.
struct Source<'t> {
    text: &'t str,
    lines: Vec<usize>,
    comments: Vec<crate::comments::Span>,
}

impl<'t> Source<'t> {
    fn new(text: &'t str) -> Self {
        let breaks = text.match_indices('\n').map(|(at, _)| at + 1);
        Self {
            text,
            lines: std::iter::once(0).chain(breaks).collect(),
            comments: crate::comments::spans(text.as_bytes()),
        }
    }

    /// The comments right above the line `at` is on, and below `floor`'s.
    fn above(&self, at: usize, floor: Option<usize>) -> Vec<Leading> {
        let line = self.line_of(at);
        let lowest = floor.map_or(0, |floor| self.line_of(floor) + 1);
        let Some(closest) = (lowest..line).rev().find(|&n| !self.is_read_past(n)) else {
            return Vec::new();
        };
        let first = self.first(closest);
        match self.comment_around(first) {
            Some(k) if self.comments[k].start == first && self.is_line_comment(k) => {
                self.run(closest, lowest)
            }
            Some(k)
                if self.starts_line(k) && self.blank(self.comments[k].end, self.lines[line]) =>
            {
                vec![Leading {
                    comment: k,
                    place: Place::Above,
                }]
            }
            Some(k) if self.comments[k].start == first => vec![Leading {
                comment: k,
                place: Place::Trailing,
            }],
            Some(k) => self.trailing(closest, self.comments[k].end),
            None => self.trailing(closest, first),
        }
    }

    /// The line comments that start the lines up from `from`, past blank lines and one-line
    /// attributes, but not up to `lowest`'s, nor those in an example in documentation,
    /// which are about other code.
    fn run(&self, from: usize, lowest: usize) -> Vec<Leading> {
        let mut found = Vec::new();
        let mut in_example = false;
        for line in (lowest..=from).rev().filter(|&n| !self.is_read_past(n)) {
            let Some(k) = self
                .comment_at(self.first(line))
                .filter(|&k| self.is_line_comment(k))
            else {
                break;
            };
            if self.is_fence(k) {
                in_example = !in_example;
            }
            if !in_example {
                found.push(Leading {
                    comment: k,
                    place: Place::Above,
                });
            }
        }
        found
    }

    /// The first comment on `line` from `from`, after code.
    fn trailing(&self, line: usize, from: usize) -> Vec<Leading> {
        let k = self
            .comments
            .partition_point(|comment| comment.start < from);
        let ends = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
        self.comments
            .get(k)
            .filter(|comment| comment.start < ends)
            .map(|_| Leading {
                comment: k,
                place: Place::Trailing,
            })
            .into_iter()
            .collect()
    }

    /// The comment a block opens with, when its `{` ends at `opens`.
    fn opening(&self, opens: usize) -> Option<Leading> {
        let rest = self.text.get(opens..)?;
        let first = opens + (rest.len() - rest.trim_start().len());
        self.comment_at(first).map(|k| Leading {
            comment: k,
            place: Place::Opening,
        })
    }

    fn line_of(&self, at: usize) -> usize {
        self.lines.partition_point(|&starts| starts <= at) - 1
    }

    fn line(&self, n: usize) -> &'t str {
        let ends = self.lines.get(n + 1).copied().unwrap_or(self.text.len());
        &self.text[self.lines[n]..ends]
    }

    /// Where line `n`'s first character other than whitespace is, or its end.
    fn first(&self, n: usize) -> usize {
        let line = self.line(n);
        self.lines[n] + (line.len() - line.trim_start().len())
    }

    /// Whether clippy reads past line `n`: a blank one, or a whole attribute.
    fn is_read_past(&self, n: usize) -> bool {
        let line = self.line(n).trim();
        line.is_empty()
            || ((line.starts_with("#[") || line.starts_with("#![")) && line.ends_with(']'))
    }

    /// The comment that starts at `at`.
    fn comment_at(&self, at: usize) -> Option<usize> {
        self.comments
            .binary_search_by_key(&at, |comment| comment.start)
            .ok()
    }

    /// The comment `at` is in.
    fn comment_around(&self, at: usize) -> Option<usize> {
        let k = self
            .comments
            .partition_point(|comment| comment.start <= at)
            .checked_sub(1)?;
        (at < self.comments[k].end).then_some(k)
    }

    fn is_line_comment(&self, k: usize) -> bool {
        self.text[self.comments[k].start..].starts_with("//")
    }

    /// Whether comment `k` is the first thing on its line.
    fn starts_line(&self, k: usize) -> bool {
        let starts = self.comments[k].start;
        self.first(self.line_of(starts)) == starts
    }

    /// Whether comment `k` opens or closes an example in documentation.
    fn is_fence(&self, k: usize) -> bool {
        let text = &self.text[self.comments[k].start..self.comments[k].end];
        text.strip_prefix("///")
            .or_else(|| text.strip_prefix("//!"))
            .is_some_and(|doc| doc.trim_start().starts_with("```"))
    }

    /// Whether there's only whitespace from `from` to `to`.
    fn blank(&self, from: usize, to: usize) -> bool {
        self.text
            .get(from..to)
            .is_some_and(|text| text.trim().is_empty())
    }
}

fn part(role: &str, text: String) -> Part {
    Part {
        role: role.to_owned(),
        node: "comment".to_owned(),
        text,
        children: 0,
    }
}

fn start(span: Span) -> usize {
    span.byte_range().start
}

/// Where `item`'s last token is.
fn item_end(item: &Item) -> Option<Span> {
    Some(match item {
        Item::Const(item) => item.semi_token.spans[0],
        Item::Enum(item) => item.brace_token.span.close(),
        Item::ExternCrate(item) => item.semi_token.spans[0],
        Item::Fn(item) => item.block.brace_token.span.close(),
        Item::ForeignMod(item) => item.brace_token.span.close(),
        Item::Impl(item) => item.brace_token.span.close(),
        Item::Macro(item) => item
            .semi_token
            .map_or_else(|| item.mac.delimiter.span().close(), |semi| semi.spans[0]),
        Item::Mod(item) => match (&item.content, item.semi) {
            (Some((brace, _)), _) => brace.span.close(),
            (None, semi) => semi?.spans[0],
        },
        Item::Static(item) => item.semi_token.spans[0],
        Item::Struct(item) => match (&item.fields, item.semi_token) {
            (syn::Fields::Named(fields), _) => fields.brace_token.span.close(),
            (_, semi) => semi?.spans[0],
        },
        Item::Trait(item) => item.brace_token.span.close(),
        Item::TraitAlias(item) => item.semi_token.spans[0],
        Item::Type(item) => item.semi_token.spans[0],
        Item::Union(item) => item.fields.brace_token.span.close(),
        Item::Use(item) => item.semi_token.spans[0],
        _ => return None,
    })
}

/// An expression's first token past its attributes, found down its left edge rather than
/// through `Spanned`, which writes out the whole expression.
fn first_token(expr: &Expr) -> Span {
    match expr {
        Expr::Assign(e) => first_token(&e.left),
        Expr::Await(e) => first_token(&e.base),
        Expr::Binary(e) => first_token(&e.left),
        Expr::Call(e) => first_token(&e.func),
        Expr::Cast(e) => first_token(&e.expr),
        Expr::Field(e) => first_token(&e.base),
        Expr::Group(e) => first_token(&e.expr),
        Expr::Index(e) => first_token(&e.expr),
        Expr::MethodCall(e) => first_token(&e.receiver),
        Expr::Try(e) => first_token(&e.expr),
        Expr::Range(syn::ExprRange {
            start: Some(start), ..
        }) => first_token(start),
        Expr::Array(e) => e.bracket_token.span.open(),
        Expr::Repeat(e) => e.bracket_token.span.open(),
        Expr::Paren(e) => e.paren_token.span.open(),
        Expr::Tuple(e) => e.paren_token.span.open(),
        Expr::Async(e) => e.async_token.span,
        Expr::Break(e) => e.break_token.span,
        Expr::Const(e) => e.const_token.span,
        Expr::Continue(e) => e.continue_token.span,
        Expr::If(e) => e.if_token.span,
        Expr::Infer(e) => e.underscore_token.span,
        Expr::Let(e) => e.let_token.span,
        Expr::Lit(e) => e.lit.span(),
        Expr::Match(e) => e.match_token.span,
        Expr::RawAddr(e) => e.and_token.span,
        Expr::Reference(e) => e.and_token.span,
        Expr::Return(e) => e.return_token.span,
        Expr::TryBlock(e) => e.try_token.span,
        Expr::Unsafe(e) => e.unsafe_token.span,
        Expr::Yield(e) => e.yield_token.span,
        Expr::Macro(e) => path_token(&e.mac.path),
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Deref(star),
            ..
        }) => star.spans[0],
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Not(not),
            ..
        }) => not.spans[0],
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(minus),
            ..
        }) => minus.spans[0],
        Expr::Path(syn::ExprPath {
            qself: None, path, ..
        })
        | Expr::Struct(syn::ExprStruct {
            qself: None, path, ..
        }) => path_token(path),
        Expr::Block(syn::ExprBlock { label, block, .. }) => {
            label_token(label.as_ref()).unwrap_or_else(|| block.brace_token.span.open())
        }
        Expr::ForLoop(e) => label_token(e.label.as_ref()).unwrap_or(e.for_token.span),
        Expr::Loop(e) => label_token(e.label.as_ref()).unwrap_or(e.loop_token.span),
        Expr::While(e) => label_token(e.label.as_ref()).unwrap_or(e.while_token.span),
        // Closures, qualified paths and ranges without a start are rare enough here to
        // be read whole.
        other => syn::spanned::Spanned::span(other),
    }
}

fn path_token(path: &syn::Path) -> Span {
    match (&path.leading_colon, path.segments.first()) {
        (Some(colon), _) => colon.spans[0],
        (None, Some(segment)) => segment.ident.span(),
        (None, None) => syn::spanned::Spanned::span(path),
    }
}

fn label_token(label: Option<&syn::Label>) -> Option<Span> {
    label.map(|label| label.name.apostrophe)
}
