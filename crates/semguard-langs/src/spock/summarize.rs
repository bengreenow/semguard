//! Summarize a parsed `.spock` file into [`FileSummary`].

use std::ops::Range;

use semguard_graph::comments::{self, Lines};
use semguard_lang::summary::{
    Comment, CommentKind, Decl, DeclKind, FileSummary, Import, MemberCall, NameRef, NameUse,
    Unknown,
};
use spock_syntax::Span;
use spock_syntax::ast::{AnyBody, Block, Expr, ExprKind, FnItem, Item, ModelEntry, Stmt};

use super::ast::ParsedSpock;

pub fn summarize(text: &str, parsed: &ParsedSpock) -> FileSummary {
    let lines = Lines::of(text);
    let mut summary = FileSummary {
        comments: scan_comments(text, &lines),
        error: parsed.error().map(str::to_owned),
        ..FileSummary::default()
    };
    let Some(file) = parsed.file() else {
        return summary;
    };
    for item in &file.items {
        collect_item(item, &lines, &mut summary);
    }
    summary
}

fn push_decl(
    summary: &mut FileSummary,
    kind: DeclKind,
    name: String,
    parent: Option<u32>,
    lines: &Lines,
    span: Span,
) -> u32 {
    let lo = span.lo as usize;
    let hi = span.hi as usize;
    let line = lines.line_of(lo);
    let end_line = lines.line_of(hi.saturating_sub(1).max(lo));
    let span_lines = end_line.saturating_sub(line).saturating_add(1);
    let bytes = (span.lo, span.hi);
    let id = u32::try_from(summary.decls.len()).unwrap_or(u32::MAX);
    summary.decls.push(Decl {
        kind,
        name,
        parent,
        namespace: None,
        line,
        lines: span_lines,
        bytes,
        modifiers: Vec::new(),
        params: Vec::new(),
        returns: None,
    });
    id
}

fn collect_item(item: &Item, lines: &Lines, summary: &mut FileSummary) {
    match item {
        Item::Use(u) => {
            summary.imports.push(Import {
                path: u
                    .module
                    .segments()
                    .map(|segment| segment.text.clone())
                    .collect(),
                alias: u.alias.as_ref().map(|a| a.text.clone()),
                is_static: false,
                level: 0,
                line: lines.line_of(u.span.lo as usize),
            });
        }
        Item::Const(c) => {
            let scope = push_decl(
                summary,
                DeclKind::Variable,
                c.name.text.clone(),
                None,
                lines,
                c.span,
            );
            if let Some(expr) = &c.value {
                collect_expr(expr, Some(scope), lines, summary);
            }
        }
        Item::Type(t) => {
            push_decl(
                summary,
                DeclKind::TypeAlias,
                t.name.text.clone(),
                None,
                lines,
                t.span,
            );
        }
        Item::Struct(s) => {
            let parent = push_decl(
                summary,
                DeclKind::Struct,
                s.name.text.clone(),
                None,
                lines,
                s.span,
            );
            for field in &s.fields {
                push_decl(
                    summary,
                    DeclKind::Field,
                    field.name.text.clone(),
                    Some(parent),
                    lines,
                    field.span,
                );
            }
        }
        Item::Impl(imp) => {
            let parent = summary
                .decls
                .iter()
                .position(|d| d.name == imp.ty.text && d.parent.is_none())
                .and_then(|idx| u32::try_from(idx).ok());
            for func in &imp.items {
                collect_fn(func, parent, lines, summary);
            }
        }
        Item::Fn(func) => collect_fn(func, None, lines, summary),
        Item::Spec(spec) => {
            collect_model_block(&spec.name.text, spec.span, &spec.entries, lines, summary);
        }
        Item::Model(model) => {
            collect_model_block(&model.name.text, model.span, &model.entries, lines, summary);
        }
    }
}

fn collect_model_block(
    name: &str,
    span: Span,
    entries: &[ModelEntry],
    lines: &Lines,
    summary: &mut FileSummary,
) {
    let scope = push_decl(
        summary,
        DeclKind::Module,
        name.to_owned(),
        None,
        lines,
        span,
    );
    for entry in entries {
        collect_model_entry(entry, scope, lines, summary);
    }
}

fn collect_fn(func: &FnItem, parent: Option<u32>, lines: &Lines, summary: &mut FileSummary) {
    let kind = if parent.is_some() {
        DeclKind::Method
    } else {
        DeclKind::Function
    };
    let scope = push_decl(
        summary,
        kind,
        func.name.text.clone(),
        parent,
        lines,
        func.span,
    );
    collect_block(&func.body, Some(scope), lines, summary);
}

fn collect_model_entry(entry: &ModelEntry, scope: u32, lines: &Lines, summary: &mut FileSummary) {
    match entry {
        ModelEntry::Const { value, .. } | ModelEntry::Set { value, .. } => {
            collect_expr(value, Some(scope), lines, summary);
        }
        ModelEntry::Spec { spec, span } => {
            summary.refs.push(NameRef {
                scope: Some(scope),
                path: spec.segments.iter().map(|s| s.text.clone()).collect(),
                kind: NameUse::Type,
                unknown: Unknown::Outside,
                line: lines.line_of(span.lo as usize),
            });
        }
        ModelEntry::Atoms { .. } | ModelEntry::Refines { .. } => {}
    }
}

fn collect_block(block: &Block, scope: Option<u32>, lines: &Lines, summary: &mut FileSummary) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::RequireLet { value, .. } => {
                collect_expr(value, scope, lines, summary);
            }
            Stmt::Require { cond, .. } => collect_expr(cond, scope, lines, summary),
        }
    }
    collect_expr(&block.tail, scope, lines, summary);
}

fn collect_expr(expr: &Expr, scope: Option<u32>, lines: &Lines, summary: &mut FileSummary) {
    match &expr.kind {
        ExprKind::Path(path) => {
            summary.refs.push(NameRef {
                scope,
                path: path.segments.iter().map(|s| s.text.clone()).collect(),
                kind: NameUse::Call,
                unknown: Unknown::Outside,
                line: lines.line_of(expr.span.lo as usize),
            });
        }
        ExprKind::Call { callee, args } => {
            collect_expr(callee, scope, lines, summary);
            for arg in args {
                collect_expr(&arg.value, scope, lines, summary);
            }
        }
        ExprKind::Method {
            receiver,
            method,
            args,
        } => {
            collect_expr(receiver, scope, lines, summary);
            summary.calls.push(MemberCall {
                scope,
                name: method.text.clone(),
                line: lines.line_of(method.span.lo as usize),
            });
            for arg in args {
                collect_expr(&arg.value, scope, lines, summary);
            }
        }
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => {
            collect_expr(cond, scope, lines, summary);
            collect_block(then, scope, lines, summary);
            if let Some(alt) = otherwise {
                collect_expr(alt, scope, lines, summary);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_expr(scrutinee, scope, lines, summary);
            for arm in arms {
                collect_expr(&arm.body, scope, lines, summary);
            }
        }
        ExprKind::Block(block)
        | ExprKind::Quant { body: block, .. }
        | ExprKind::Within { body: block, .. } => {
            collect_block(block, scope, lines, summary);
        }
        ExprKind::Closure { body, .. } => collect_expr(body, scope, lines, summary),
        ExprKind::Binary { lhs, rhs, .. } => {
            collect_expr(lhs, scope, lines, summary);
            collect_expr(rhs, scope, lines, summary);
        }
        ExprKind::Unary { operand, .. } => collect_expr(operand, scope, lines, summary),
        ExprKind::Any { body, .. } => match body {
            AnyBody::Arms(arms) => {
                for arm in arms {
                    collect_expr(arm, scope, lines, summary);
                }
            }
            AnyBody::Block(block) => collect_block(block, scope, lines, summary),
        },
        ExprKind::Random { set, outcome, .. } => {
            collect_expr(set, scope, lines, summary);
            collect_block(outcome, scope, lines, summary);
        }
        ExprKind::Set(items) | ExprKind::Seq(items) | ExprKind::Tuple(items) => {
            for item in items {
                collect_expr(item, scope, lines, summary);
            }
        }
        _ => {}
    }
}

fn scan_comments(text: &str, lines: &Lines) -> Vec<Comment> {
    let mut spans: Vec<Range<usize>> = Vec::new();
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let stripped = raw.trim_end_matches(['\r', '\n']);
        let lead = stripped.len() - stripped.trim_start().len();
        if stripped[lead..].starts_with("//") {
            spans.push((offset + lead)..(offset + stripped.len()));
        }
        offset += raw.len();
    }
    spans
        .iter()
        .enumerate()
        .map(|(at, span)| {
            let written = &text[span.clone()];
            let kind = if written.starts_with("///") || written.starts_with("//!") {
                CommentKind::Doc
            } else {
                CommentKind::Line
            };
            let body = written
                .trim_start_matches('/')
                .trim_start_matches('!')
                .trim()
                .to_owned();
            Comment {
                kind,
                text: body,
                line: lines.line_of(span.start),
                placement: comments::placement(text, &spans, at),
            }
        })
        .collect()
}
