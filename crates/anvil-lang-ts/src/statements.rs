//! Statements as facts, for rules about how code is laid out.
//!
//! - `ts:statement(S, List, Kind, File, Line)`: each statement of a list (the file's,
//!   a block's, a function body's, a `case`'s; a `switch`'s cases), by its kind: its
//!   keyword (`const`, `return`, `if`, ...), `expression`, `block`, `function`,
//!   `declare_function` (an overload, without a body), `class`, `type`, `interface`,
//!   `import`, `export` (of no declaration), `case`. An exported declaration is of its
//!   declaration's kind, and `ts:exported`. A file's own statements' list is the file.
//! - `ts:next_statement(A, B, Gap)`: `B` follows `A` in their list, with a `blank` line
//!   between them (outside comments) or `none`.
//! - `ts:multiline(S)`, `ts:exported(S)`.

use oxc_ast::AstKind;
use oxc_ast::ast::{Declaration, Statement, SwitchCase};
use oxc_span::{GetSpan, Span};
use oxc_syntax::node::NodeId;

use crate::cx::Cx;
use crate::ids::Kind;

/// A statement of a list: its node, span, kind and whether it's exported.
struct Item {
    node: NodeId,
    span: Span,
    kind: &'static str,
    exported: bool,
}

/// The facts of a node that has a list of statements.
pub(crate) fn node(cx: &mut Cx<'_, '_>, kind: AstKind<'_>) {
    let items: Vec<Item> = match kind {
        AstKind::Program(program) => items(&program.body),
        AstKind::BlockStatement(block) => items(&block.body),
        AstKind::FunctionBody(body) => items(&body.statements),
        AstKind::StaticBlock(block) => items(&block.body),
        AstKind::TSModuleBlock(block) => items(&block.body),
        AstKind::SwitchCase(case) => items(&case.consequent),
        AstKind::SwitchStatement(switch) => switch.cases.iter().map(case).collect(),
        _ => return,
    };
    let list = match kind {
        AstKind::Program(_) => cx.ids.path().to_owned(),
        kind => cx.id(kind.node_id(), Kind::Statement),
    };
    list_facts(cx, &list, &items);
}

fn list_facts(cx: &mut Cx<'_, '_>, list: &str, items: &[Item]) {
    let ids: Vec<String> = items
        .iter()
        .map(|item| cx.id(item.node, Kind::Statement))
        .collect();
    for (item, id) in items.iter().zip(&ids) {
        cx.put_at("ts:statement", &[id, list, item.kind], item.span);
        cx.node_link("ts:statement_node", id, item.node);
        if item.exported {
            cx.put("ts:exported", &[id]);
        }
        if cx.line(item.span) != cx.out.line_of(item.span.end.saturating_sub(1)) {
            cx.put("ts:multiline", &[id]);
        }
    }
    for (pair, ids) in items.windows(2).zip(ids.windows(2)) {
        let gap = if blank_between(cx, pair[0].span.end, pair[1].span.start) {
            "blank"
        } else {
            "none"
        };
        cx.put("ts:next_statement", &[&ids[0], &ids[1], gap]);
    }
}

fn items(statements: &[Statement<'_>]) -> Vec<Item> {
    statements
        .iter()
        .map(|statement| {
            let (kind, exported) = kind_of(statement);
            Item {
                node: statement.node_id(),
                span: statement.span(),
                kind,
                exported,
            }
        })
        .collect()
}

fn case(case: &SwitchCase<'_>) -> Item {
    Item {
        node: case.node_id(),
        span: case.span,
        kind: if case.test.is_some() {
            "case"
        } else {
            "default"
        },
        exported: false,
    }
}

/// A statement's kind, and whether it exports the declaration it's of.
fn kind_of(statement: &Statement<'_>) -> (&'static str, bool) {
    let kind = match statement {
        Statement::BlockStatement(_) => "block",
        Statement::BreakStatement(_) => "break",
        Statement::ContinueStatement(_) => "continue",
        Statement::DebuggerStatement(_) => "debugger",
        Statement::DoWhileStatement(_) => "do",
        Statement::EmptyStatement(_) => "empty",
        Statement::ExpressionStatement(_) => "expression",
        Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::ForStatement(_) => "for",
        Statement::IfStatement(_) => "if",
        Statement::LabeledStatement(labeled) => return kind_of(&labeled.body),
        Statement::ReturnStatement(_) => "return",
        Statement::SwitchStatement(_) => "switch",
        Statement::ThrowStatement(_) => "throw",
        Statement::TryStatement(_) => "try",
        Statement::WhileStatement(_) => "while",
        Statement::WithStatement(_) => "with",
        Statement::ImportDeclaration(_) | Statement::TSImportEqualsDeclaration(_) => "import",
        Statement::ExportDeclaration(export) => {
            return (declaration_kind(&export.declaration), true);
        }
        statement => match statement.as_declaration() {
            Some(declaration) => declaration_kind(declaration),
            None => "export",
        },
    };
    (kind, false)
}

fn declaration_kind(declaration: &Declaration<'_>) -> &'static str {
    match declaration {
        Declaration::VariableDeclaration(variable) => match variable.kind.as_str() {
            "await using" => "using",
            kind => kind,
        },
        Declaration::FunctionDeclaration(function) if function.body.is_none() => "declare_function",
        Declaration::FunctionDeclaration(_) => "function",
        Declaration::ClassDeclaration(_) => "class",
        Declaration::TSTypeAliasDeclaration(_) => "type",
        Declaration::TSInterfaceDeclaration(_) => "interface",
        Declaration::TSEnumDeclaration(_) => "enum",
        Declaration::TSImportEqualsDeclaration(_) => "import",
        _ => "namespace",
    }
}

/// Whether a line between `from` and `to` is blank: no code, nor a comment, on it.
fn blank_between(cx: &Cx<'_, '_>, from: u32, to: u32) -> bool {
    let comments = &cx.nodes.program().comments;
    let first = comments.partition_point(|comment| comment.span.end <= from);
    let mut inside = comments[first..]
        .iter()
        .take_while(|comment| comment.span.start < to)
        .map(|comment| comment.span)
        .peekable();
    let mut newlines = 0;
    let mut at = from;
    for c in cx.text(Span::new(from, to)).chars() {
        let here = at;
        at += u32::try_from(c.len_utf8()).unwrap_or(1);
        while inside.next_if(|span| span.end <= here).is_some() {}
        if inside.peek().is_some_and(|span| span.start <= here) {
            newlines = 0;
        } else if c == '\n' {
            newlines += 1;
            if newlines >= 2 {
                return true;
            }
        } else if !c.is_whitespace() {
            newlines = 0;
        }
    }
    false
}
