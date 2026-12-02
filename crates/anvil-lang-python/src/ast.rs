//! Rule-agnostic full-AST small facts for Python (from Ruff's AST), emitted directly into
//! [`datafox::NumberedFacts`] (RFD0024).

use std::sync::Arc;

use anvil_graph::comments::Lines;
use anvil_lang::ast::{MAX_TEXT, emit_header};
use anvil_lang::{FileSummary, NumberedFile};
use datafox::NumberedFactsBuilder;
use ruff_python_ast::{self as ast, ExceptHandler, Expr, ParameterWithDefault, Stmt};
use ruff_python_parser::{Mode, ParseOptions, Parsed, parse_unchecked};
use ruff_text_size::{Ranged, TextRange};
use rustc_hash::FxHashMap;

use crate::Python;

/// A Python file's source text and Ruff AST, kept across Step 1 → Step 3 so a file is
/// parsed once.
pub struct ParsedPython {
    text: Arc<str>,
    parsed: Parsed<ast::Mod>,
}

impl std::fmt::Debug for ParsedPython {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParsedPython")
            .field("bytes", &self.text.len())
            .finish_non_exhaustive()
    }
}

impl ParsedPython {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let parsed = parse_unchecked(text, ParseOptions::from(Mode::Module));
        Self {
            text: Arc::from(text),
            parsed,
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn parsed(&self) -> &Parsed<ast::Mod> {
        &self.parsed
    }
}

/// Emits a Python file's header facts + full Ruff AST straight into [`NumberedFacts`].
#[must_use]
pub fn numbered(path: &str, summary: &FileSummary, parsed: &ParsedPython) -> NumberedFile {
    let mut builder = NumberedFactsBuilder::new();
    let header = emit_header::<Python>(&mut builder, path, summary);
    let mut decl_by_span: FxHashMap<(u32, u32), Vec<u32>> = FxHashMap::default();
    for (decl, &sym_num) in summary.decls.iter().zip(&header.decl_nums) {
        if decl.bytes != (0, 0) {
            decl_by_span.entry(decl.bytes).or_default().push(sym_num);
        }
    }

    let lines = Lines::of(parsed.text());
    let text = parsed.text();
    let est = (text.len() / 16).max(16);
    let mut emitter = Emitter {
        builder: &mut builder,
        text,
        lines: &lines,
        decl_by_span,
        nodes: Vec::with_capacity(est * 5),
        parents: Vec::with_capacity(est * 4),
        texts: Vec::with_capacity(est * 2),
        decl_nodes: Vec::with_capacity((summary.decls.len() + 1) * 2),
        next_id: 1,
        max_int: 1,
    };

    if let Some(module) = parsed.parsed().syntax().as_module() {
        let root_id = emitter.push_node("Module", module.range, module.body.len(), None);
        emitter
            .decl_nodes
            .extend_from_slice(&[header.file_num, root_id]);
        emitter.emit_stmts(&module.body, root_id, "body");
    }

    let max_int = emitter.max_int;
    let nodes = emitter.nodes;
    let parents = emitter.parents;
    let texts = emitter.texts;
    let decl_nodes = emitter.decl_nodes;

    builder.u32(max_int);
    builder.extend_rows(header.rels.of("node"), 5, nodes);
    builder.extend_rows(header.rels.of("parent"), 4, parents);
    builder.extend_rows(header.rels.of("text"), 2, texts);
    builder.extend_rows(header.rels.of("decl_node"), 2, decl_nodes);

    (builder.finish(), header.definitions)
}

struct Emitter<'a> {
    builder: &'a mut NumberedFactsBuilder,
    text: &'a str,
    lines: &'a Lines,
    decl_by_span: FxHashMap<(u32, u32), Vec<u32>>,
    nodes: Vec<u32>,
    parents: Vec<u32>,
    texts: Vec<u32>,
    decl_nodes: Vec<u32>,
    next_id: u32,
    max_int: u32,
}

impl Emitter<'_> {
    fn push_node(
        &mut self,
        kind: &str,
        range: TextRange,
        children: usize,
        parent: Option<(u32, &str, u32)>,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let kind_num = self.builder.str(kind);
        let start = range.start().to_usize();
        let end = range.end().to_usize();
        let line = self.lines.line_of(start);
        let end_line = self.lines.line_of(end.saturating_sub(1).max(start));
        let children_u32 = u32::try_from(children).unwrap_or(u32::MAX);
        self.max_int = self
            .max_int
            .max(id)
            .max(line)
            .max(end_line)
            .max(children_u32);
        self.nodes
            .extend_from_slice(&[id, kind_num, line, end_line, children_u32]);

        if let Some((parent_id, field, index)) = parent {
            let field_num = self.builder.str(field);
            self.max_int = self.max_int.max(index);
            self.parents
                .extend_from_slice(&[id, parent_id, field_num, index]);
        }

        let span = (range.start().to_u32(), range.end().to_u32());
        if let Some(syms) = self.decl_by_span.remove(&span) {
            for sym in syms {
                self.decl_nodes.extend_from_slice(&[sym, id]);
            }
        }
        id
    }

    fn push_text(&mut self, id: u32, value: &str) {
        let trimmed = value.trim_end();
        if trimmed.len() <= MAX_TEXT && !trimmed.contains('\n') {
            let text_num = self.builder.str(trimmed);
            self.texts.extend_from_slice(&[id, text_num]);
        }
    }

    fn emit_stmts(&mut self, stmts: &[Stmt], parent: u32, field: &str) {
        for (ix, stmt) in stmts.iter().enumerate() {
            let ix = u32::try_from(ix).unwrap_or(u32::MAX);
            self.emit_stmt(stmt, parent, field, ix);
        }
    }

    fn emit_stmt(&mut self, stmt: &Stmt, parent: u32, field: &str, index: u32) {
        let id = self.push_node(
            stmt_kind(stmt),
            stmt.range(),
            0,
            Some((parent, field, index)),
        );
        match stmt {
            Stmt::FunctionDef(func) => self.emit_function(func, id),
            Stmt::ClassDef(cls) => self.emit_class(cls, id),
            Stmt::If(_) | Stmt::For(_) | Stmt::While(_) | Stmt::With(_) | Stmt::Match(_) => {
                self.emit_control(stmt, id);
            }
            Stmt::Try(attempt) => self.emit_try(attempt, id),
            Stmt::Import(import) => self.emit_aliases(&import.names, id),
            Stmt::ImportFrom(import) => self.emit_aliases(&import.names, id),
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    self.emit_expr(exc, id, "exc", 0);
                }
                if let Some(cause) = &raise.cause {
                    self.emit_expr(cause, id, "cause", 0);
                }
            }
            Stmt::Assert(assert) => {
                self.emit_expr(&assert.test, id, "test", 0);
                if let Some(msg) = &assert.msg {
                    self.emit_expr(msg, id, "msg", 0);
                }
            }
            Stmt::Expr(expr) => self.emit_expr(&expr.value, id, "value", 0),
            Stmt::Return(ret) => {
                if let Some(value) = &ret.value {
                    self.emit_expr(value, id, "value", 0);
                }
            }
            Stmt::Assign(assign) => {
                for (ix, t) in assign.targets.iter().enumerate() {
                    self.emit_expr(t, id, "targets", u32::try_from(ix).unwrap_or(u32::MAX));
                }
                self.emit_expr(&assign.value, id, "value", 0);
            }
            Stmt::AnnAssign(assign) => {
                self.emit_expr(&assign.target, id, "target", 0);
                self.emit_expr(&assign.annotation, id, "annotation", 0);
                if let Some(value) = &assign.value {
                    self.emit_expr(value, id, "value", 0);
                }
            }
            Stmt::AugAssign(assign) => {
                self.emit_expr(&assign.target, id, "target", 0);
                self.emit_expr(&assign.value, id, "value", 0);
            }
            Stmt::Delete(del) => {
                for (ix, t) in del.targets.iter().enumerate() {
                    self.emit_expr(t, id, "targets", u32::try_from(ix).unwrap_or(u32::MAX));
                }
            }
            Stmt::TypeAlias(alias) => self.emit_expr(&alias.value, id, "value", 0),
            Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    fn emit_control(&mut self, stmt: &Stmt, id: u32) {
        match stmt {
            Stmt::If(branch) => {
                self.emit_expr(&branch.test, id, "test", 0);
                self.emit_stmts(&branch.body, id, "body");
                for (ix, clause) in branch.elif_else_clauses.iter().enumerate() {
                    let ix = u32::try_from(ix).unwrap_or(u32::MAX);
                    let cid =
                        self.push_node("ElifElseClause", clause.range, 0, Some((id, "orelse", ix)));
                    if let Some(test) = &clause.test {
                        self.emit_expr(test, cid, "test", 0);
                    }
                    self.emit_stmts(&clause.body, cid, "body");
                }
            }
            Stmt::For(each) => {
                self.emit_expr(&each.target, id, "target", 0);
                self.emit_expr(&each.iter, id, "iter", 0);
                self.emit_stmts(&each.body, id, "body");
                self.emit_stmts(&each.orelse, id, "orelse");
            }
            Stmt::While(each) => {
                self.emit_expr(&each.test, id, "test", 0);
                self.emit_stmts(&each.body, id, "body");
                self.emit_stmts(&each.orelse, id, "orelse");
            }
            Stmt::With(with) => {
                for (ix, item) in with.items.iter().enumerate() {
                    let ix = u32::try_from(ix).unwrap_or(u32::MAX);
                    self.emit_expr(&item.context_expr, id, "items", ix);
                }
                self.emit_stmts(&with.body, id, "body");
            }
            Stmt::Match(each) => {
                self.emit_expr(&each.subject, id, "subject", 0);
                for (ix, case) in each.cases.iter().enumerate() {
                    let ix = u32::try_from(ix).unwrap_or(u32::MAX);
                    let cid = self.push_node("MatchCase", case.range, 0, Some((id, "cases", ix)));
                    if let Some(guard) = &case.guard {
                        self.emit_expr(guard, cid, "guard", 0);
                    }
                    self.emit_stmts(&case.body, cid, "body");
                }
            }
            _ => {}
        }
    }

    fn emit_function(&mut self, func: &ast::StmtFunctionDef, id: u32) {
        for (ix, dec) in func.decorator_list.iter().enumerate() {
            self.emit_expr(
                &dec.expression,
                id,
                "decorator",
                u32::try_from(ix).unwrap_or(u32::MAX),
            );
        }
        let all_params = func
            .parameters
            .posonlyargs
            .iter()
            .chain(&func.parameters.args)
            .chain(&func.parameters.kwonlyargs);
        for (ix, param) in all_params.enumerate() {
            self.emit_param(param, id, u32::try_from(ix).unwrap_or(u32::MAX));
        }
        if let Some(returns) = &func.returns {
            self.emit_expr(returns, id, "returns", 0);
        }
        self.emit_stmts(&func.body, id, "body");
    }

    fn emit_param(&mut self, param: &ParameterWithDefault, parent: u32, index: u32) {
        let pid = self.push_node(
            "ParameterWithDefault",
            param.parameter.range,
            usize::from(param.default.is_some()),
            Some((parent, "params", index)),
        );
        self.push_text(pid, param.parameter.name.as_str());
        if let Some(default) = &param.default {
            self.emit_expr(default, pid, "default", 0);
        }
    }

    fn emit_class(&mut self, cls: &ast::StmtClassDef, id: u32) {
        for (ix, dec) in cls.decorator_list.iter().enumerate() {
            self.emit_expr(
                &dec.expression,
                id,
                "decorator",
                u32::try_from(ix).unwrap_or(u32::MAX),
            );
        }
        if let Some(arguments) = &cls.arguments {
            for (ix, arg) in arguments.args.iter().enumerate() {
                self.emit_expr(arg, id, "bases", u32::try_from(ix).unwrap_or(u32::MAX));
            }
        }
        self.emit_stmts(&cls.body, id, "body");
    }

    fn emit_try(&mut self, attempt: &ast::StmtTry, id: u32) {
        self.emit_stmts(&attempt.body, id, "body");
        for (ix, handler) in attempt.handlers.iter().enumerate() {
            let ExceptHandler::ExceptHandler(h) = handler;
            let ix = u32::try_from(ix).unwrap_or(u32::MAX);
            let hid = self.push_node(
                "ExceptHandler",
                h.range,
                h.body.len(),
                Some((id, "handlers", ix)),
            );
            if let Some(ty) = &h.type_ {
                self.emit_expr(ty, hid, "type", 0);
            }
            self.emit_stmts(&h.body, hid, "body");
        }
        self.emit_stmts(&attempt.orelse, id, "orelse");
        self.emit_stmts(&attempt.finalbody, id, "finalbody");
    }

    fn emit_aliases(&mut self, aliases: &[ast::Alias], parent: u32) {
        for (ix, alias) in aliases.iter().enumerate() {
            let ix = u32::try_from(ix).unwrap_or(u32::MAX);
            let aid = self.push_node("Alias", alias.range, 0, Some((parent, "names", ix)));
            self.push_text(aid, alias.name.as_str());
        }
    }

    fn emit_expr(&mut self, expr: &Expr, parent: u32, field: &str, index: u32) {
        let id = self.push_node(
            expr_kind(expr),
            expr.range(),
            0,
            Some((parent, field, index)),
        );
        match expr {
            Expr::Name(name) => self.push_text(id, name.id.as_str()),
            Expr::Attribute(attr) => {
                self.push_text(id, attr.attr.as_str());
                self.emit_expr(&attr.value, id, "value", 0);
            }
            Expr::EllipsisLiteral(_) => self.push_text(id, "..."),
            Expr::StringLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_) => {
                if let Some(slice) = self
                    .text
                    .get(usize::from(expr.range().start())..usize::from(expr.range().end()))
                {
                    self.push_text(id, slice);
                }
            }
            Expr::Call(call) => {
                self.emit_expr(&call.func, id, "func", 0);
                for (ix, arg) in call.arguments.args.iter().enumerate() {
                    self.emit_expr(arg, id, "args", u32::try_from(ix).unwrap_or(u32::MAX));
                }
                for (ix, kw) in call.arguments.keywords.iter().enumerate() {
                    self.emit_expr(
                        &kw.value,
                        id,
                        "keywords",
                        u32::try_from(ix).unwrap_or(u32::MAX),
                    );
                }
            }
            Expr::Tuple(t) => self.emit_exprs(&t.elts, id, "elts"),
            Expr::List(l) => self.emit_exprs(&l.elts, id, "elts"),
            Expr::Set(s) => self.emit_exprs(&s.elts, id, "elts"),
            Expr::Dict(d) => {
                for (ix, item) in d.items.iter().enumerate() {
                    let ix = u32::try_from(ix).unwrap_or(u32::MAX);
                    if let Some(k) = &item.key {
                        self.emit_expr(k, id, "keys", ix);
                    }
                    self.emit_expr(&item.value, id, "values", ix);
                }
            }
            Expr::Lambda(l) => self.emit_expr(&l.body, id, "body", 0),
            Expr::If(i) => {
                self.emit_expr(&i.test, id, "test", 0);
                self.emit_expr(&i.body, id, "body", 0);
                self.emit_expr(&i.orelse, id, "orelse", 0);
            }
            Expr::Subscript(s) => {
                self.emit_expr(&s.value, id, "value", 0);
                self.emit_expr(&s.slice, id, "slice", 0);
            }
            Expr::BinOp(b) => {
                self.emit_expr(&b.left, id, "left", 0);
                self.emit_expr(&b.right, id, "right", 0);
            }
            Expr::UnaryOp(u) => self.emit_expr(&u.operand, id, "operand", 0),
            Expr::BoolOp(b) => self.emit_exprs(&b.values, id, "values"),
            Expr::Compare(c) => {
                self.emit_exprs(&c.operands, id, "operands");
            }
            Expr::Await(a) => self.emit_expr(&a.value, id, "value", 0),
            Expr::Yield(y) => {
                if let Some(v) = &y.value {
                    self.emit_expr(v, id, "value", 0);
                }
            }
            Expr::YieldFrom(y) => self.emit_expr(&y.value, id, "value", 0),
            Expr::Starred(s) => self.emit_expr(&s.value, id, "value", 0),
            Expr::Named(n) => {
                self.emit_expr(&n.target, id, "target", 0);
                self.emit_expr(&n.value, id, "value", 0);
            }
            Expr::ListComp(c) => self.emit_comp(&c.elt, &c.generators, id),
            Expr::SetComp(c) => self.emit_comp(&c.elt, &c.generators, id),
            Expr::Generator(c) => self.emit_comp(&c.elt, &c.generators, id),
            Expr::DictComp(c) => {
                if let Some(key) = &c.key {
                    self.emit_expr(key, id, "key", 0);
                }
                self.emit_comp(&c.value, &c.generators, id);
            }
            _ => {}
        }
    }

    fn emit_exprs(&mut self, exprs: &[Expr], parent: u32, field: &str) {
        for (ix, expr) in exprs.iter().enumerate() {
            self.emit_expr(expr, parent, field, u32::try_from(ix).unwrap_or(u32::MAX));
        }
    }

    fn emit_comp(&mut self, elt: &Expr, generators: &[ast::Comprehension], parent: u32) {
        self.emit_expr(elt, parent, "elt", 0);
        for (ix, generator) in generators.iter().enumerate() {
            let ix = u32::try_from(ix).unwrap_or(u32::MAX);
            self.emit_expr(&generator.iter, parent, "iter", ix);
            self.emit_exprs(&generator.ifs, parent, "ifs");
        }
    }
}

fn stmt_kind(stmt: &Stmt) -> &'static str {
    match stmt {
        Stmt::FunctionDef(_) => "FunctionDef",
        Stmt::ClassDef(_) => "ClassDef",
        Stmt::Return(_) => "Return",
        Stmt::Delete(_) => "Delete",
        Stmt::TypeAlias(_) => "TypeAlias",
        Stmt::Assign(_) => "Assign",
        Stmt::AugAssign(_) => "AugAssign",
        Stmt::AnnAssign(_) => "AnnAssign",
        Stmt::For(_) => "For",
        Stmt::While(_) => "While",
        Stmt::If(_) => "If",
        Stmt::With(_) => "With",
        Stmt::Match(_) => "Match",
        Stmt::Raise(_) => "Raise",
        Stmt::Try(_) => "Try",
        Stmt::Assert(_) => "Assert",
        Stmt::Import(_) => "Import",
        Stmt::ImportFrom(_) => "ImportFrom",
        Stmt::Global(_) => "Global",
        Stmt::Nonlocal(_) => "Nonlocal",
        Stmt::Expr(_) => "Expr",
        Stmt::Pass(_) => "Pass",
        Stmt::Break(_) => "Break",
        Stmt::Continue(_) => "Continue",
        Stmt::IpyEscapeCommand(_) => "IpyEscapeCommand",
    }
}

fn expr_kind(expr: &Expr) -> &'static str {
    match expr {
        Expr::BoolOp(_) => "BoolOp",
        Expr::Named(_) => "Named",
        Expr::BinOp(_) => "BinOp",
        Expr::UnaryOp(_) => "UnaryOp",
        Expr::Lambda(_) => "Lambda",
        Expr::If(_) => "IfExp",
        Expr::Dict(_) => "Dict",
        Expr::Set(_) => "Set",
        Expr::ListComp(_) => "ListComp",
        Expr::SetComp(_) => "SetComp",
        Expr::DictComp(_) => "DictComp",
        Expr::Generator(_) => "Generator",
        Expr::Await(_) => "Await",
        Expr::Yield(_) => "Yield",
        Expr::YieldFrom(_) => "YieldFrom",
        Expr::Compare(_) => "Compare",
        Expr::Call(_) => "Call",
        Expr::FString(_) => "FString",
        Expr::TString(_) => "TString",
        Expr::StringLiteral(_) => "StringLiteral",
        Expr::BytesLiteral(_) => "BytesLiteral",
        Expr::NumberLiteral(_) => "NumberLiteral",
        Expr::BooleanLiteral(_) => "BooleanLiteral",
        Expr::NoneLiteral(_) => "NoneLiteral",
        Expr::EllipsisLiteral(_) => "EllipsisLiteral",
        Expr::Attribute(_) => "Attribute",
        Expr::Subscript(_) => "Subscript",
        Expr::Starred(_) => "Starred",
        Expr::Name(_) => "Name",
        Expr::List(_) => "List",
        Expr::Tuple(_) => "Tuple",
        Expr::Slice(_) => "Slice",
        Expr::IpyEscapeCommand(_) => "IpyEscapeCommand",
    }
}
