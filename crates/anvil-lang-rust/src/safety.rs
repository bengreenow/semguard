//! Where a comment says why `unsafe` code is sound, as clippy's `undocumented_unsafe_blocks`
//! reads it: on the line of its `unsafe` or right above it, and right above the statement or
//! item its expression is part of (clippy's `accept-comment-above-statement`), or that one's
//! attributes (`accept-comment-above-attributes`).
//!
//! An expression is part of a statement up to the first block, match arm, macro call or
//! type it is in. A statement of its own counts from its first line, but not one that
//! branches (`if`, `match`, `while`) or ends in `?` or `.await`, which the compiler makes
//! a `match` of. What a macro expands to decides whether clippy reads above it, and anvil
//! can't see that, so in a macro's arguments only the block's own line counts.

use proc_macro2::Span;
use rustc_hash::FxHashMap;
use syn::Expr;

use crate::summary::{FileSummary, Part};
use crate::syntax::{line, squash};

/// The lines a statement or item starts on, without its attributes and with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Statement {
    starts: u32,
    attributes: Option<u32>,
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
            starts: line(keyword),
            attributes: attrs.first().map(|attr| line(attr.pound_token.span)),
        }
    }

    /// An expression's of its own: a statement's, a block's last, an arm's or its
    /// guard's, or an assignment's; none if it branches.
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
                starts: first_line(expr),
                attributes: None,
            }),
        }
    }

    /// An assignment's, wherever it is: clippy reads above the first one around a block.
    pub fn of_assignment(assignment: &syn::ExprAssign) -> Self {
        Self {
            starts: first_line(&assignment.left),
            attributes: None,
        }
    }

    fn lines(self) -> impl Iterator<Item = u32> {
        std::iter::once(self.starts).chain(self.attributes)
    }
}

/// An `unsafe` block or `unsafe impl`: its construct, and the lines whose comments say
/// why it's sound.
#[derive(Debug)]
pub struct Unsafe {
    site: u32,
    lines: Vec<u32>,
}

impl Unsafe {
    /// The construct `site`, whose `unsafe` is `token`, in `statement`'s expression if
    /// it's in one.
    pub fn new(site: u32, token: Span, statement: Option<Statement>) -> Self {
        let mut lines = vec![line(token)];
        for at in statement.into_iter().flat_map(Statement::lines) {
            if !lines.contains(&at) {
                lines.push(at);
            }
        }
        Self { site, lines }
    }
}

/// Gives each of `unsafe_code` the lines of comment that lead it: those on each of its
/// lines, and the comments right above them, however many, up to the first line that
/// isn't one.
pub fn leading_comments(summary: &mut FileSummary, unsafe_code: &[Unsafe]) {
    let mut said: FxHashMap<u32, Vec<String>> = FxHashMap::default();
    for comment in &summary.comments {
        said.entry(comment.line).or_default();
        for (line, text) in (comment.line..).zip(comment.text.lines()) {
            said.entry(line).or_default().push(squash(text));
        }
    }
    for code in unsafe_code {
        let mut taken: Vec<u32> = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        for &at in &code.lines {
            let above = (1..at).rev().take_while(|line| said.contains_key(line));
            for line in std::iter::once(at).chain(above) {
                if let Some(lines) = said.get(&line)
                    && !taken.contains(&line)
                {
                    taken.push(line);
                    texts.extend(lines.iter().cloned());
                }
            }
        }
        let parts = &mut summary.syntax[code.site as usize].parts;
        for text in texts {
            parts.push(Part {
                role: "comment".to_owned(),
                node: "comment".to_owned(),
                text,
                children: 0,
            });
        }
    }
}

/// The line of an expression's first token past its attributes, found down its left edge
/// rather than through `Spanned`, which writes out the whole expression.
fn first_line(expr: &Expr) -> u32 {
    match expr {
        Expr::Assign(e) => first_line(&e.left),
        Expr::Await(e) => first_line(&e.base),
        Expr::Binary(e) => first_line(&e.left),
        Expr::Call(e) => first_line(&e.func),
        Expr::Cast(e) => first_line(&e.expr),
        Expr::Field(e) => first_line(&e.base),
        Expr::Group(e) => first_line(&e.expr),
        Expr::Index(e) => first_line(&e.expr),
        Expr::MethodCall(e) => first_line(&e.receiver),
        Expr::Try(e) => first_line(&e.expr),
        Expr::Range(syn::ExprRange {
            start: Some(start), ..
        }) => first_line(start),
        Expr::Array(e) => line(e.bracket_token.span.open()),
        Expr::Repeat(e) => line(e.bracket_token.span.open()),
        Expr::Paren(e) => line(e.paren_token.span.open()),
        Expr::Tuple(e) => line(e.paren_token.span.open()),
        Expr::Async(e) => line(e.async_token.span),
        Expr::Break(e) => line(e.break_token.span),
        Expr::Const(e) => line(e.const_token.span),
        Expr::Continue(e) => line(e.continue_token.span),
        Expr::If(e) => line(e.if_token.span),
        Expr::Infer(e) => line(e.underscore_token.span),
        Expr::Let(e) => line(e.let_token.span),
        Expr::Lit(e) => line(e.lit.span()),
        Expr::Match(e) => line(e.match_token.span),
        Expr::RawAddr(e) => line(e.and_token.span),
        Expr::Reference(e) => line(e.and_token.span),
        Expr::Return(e) => line(e.return_token.span),
        Expr::TryBlock(e) => line(e.try_token.span),
        Expr::Unsafe(e) => line(e.unsafe_token.span),
        Expr::Yield(e) => line(e.yield_token.span),
        Expr::Macro(e) => path_line(&e.mac.path),
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Deref(star),
            ..
        }) => line(star.spans[0]),
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Not(not),
            ..
        }) => line(not.spans[0]),
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(minus),
            ..
        }) => line(minus.spans[0]),
        Expr::Path(syn::ExprPath {
            qself: None, path, ..
        })
        | Expr::Struct(syn::ExprStruct {
            qself: None, path, ..
        }) => path_line(path),
        Expr::Block(syn::ExprBlock { label, block, .. }) => {
            label_line(label.as_ref()).unwrap_or_else(|| line(block.brace_token.span.open()))
        }
        Expr::ForLoop(e) => label_line(e.label.as_ref()).unwrap_or_else(|| line(e.for_token.span)),
        Expr::Loop(e) => label_line(e.label.as_ref()).unwrap_or_else(|| line(e.loop_token.span)),
        Expr::While(e) => label_line(e.label.as_ref()).unwrap_or_else(|| line(e.while_token.span)),
        // Closures, qualified paths and ranges without a start are rare enough here to
        // be read whole.
        other => line(syn::spanned::Spanned::span(other)),
    }
}

fn path_line(path: &syn::Path) -> u32 {
    match (&path.leading_colon, path.segments.first()) {
        (Some(colon), _) => line(colon.spans[0]),
        (None, Some(segment)) => line(segment.ident.span()),
        (None, None) => line(syn::spanned::Spanned::span(path)),
    }
}

fn label_line(label: Option<&syn::Label>) -> Option<u32> {
    label.map(|label| line(label.name.apostrophe))
}
