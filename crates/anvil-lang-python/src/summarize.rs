//! A Python file's summary, from Ruff's syntax tree.
//!
//! What's declared: classes, functions (a class's are its methods, `__init__` its
//! constructor), and the names a module or a class body assigns (variables, fields).
//! What's named: every name read that isn't a local (a parameter, or a name a function
//! assigns, a lambda or a comprehension binds), as written, and `self.x` and `cls.x`.
//! A docstring is a `doc` comment.

use std::mem;
use std::ops::Range;

use anvil_graph::comments::{self, Lines};
use anvil_lang::extract::{Binds, Extractor, Span, squash};
use anvil_lang::summary::{
    Comment, CommentKind, DeclIx, DeclKind, FileSummary, Import, NameUse, Part, Placement, Unknown,
};
use ruff_python_ast::token::{TokenKind, Tokens};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    self as ast, ExceptHandler, Expr, ExprContext, Parameter, ParameterWithDefault, Pattern, Stmt,
};
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};
use ruff_text_size::{Ranged, TextRange};
use rustc_hash::FxHashSet;

/// What `py:syntax` has: Python's constructs, with their parts (RFD0018).
pub const SITES: &[&str] = &[
    // `except E:`: each `type` it catches, and each `statement` of its body
    "except",
    // a parameter's default: its `value`
    "default",
    // a function's body, past its docstring: its `body` by its size, and its `first`
    // statement
    "function_body",
    // `from x import *`: its `module`
    "star_import",
    "global",
    "nonlocal",
    "assert",
    // each statement that holds others: its `elif`s and `else` are an `if`'s
    "if",
    "for",
    "while",
    "with",
    "match",
    "try",
];

/// The summary of the Python file `text`.
#[must_use]
pub fn summarize(text: &str) -> FileSummary {
    let parsed = parse_unchecked(text, ParseOptions::from(Mode::Module));
    let lines = Lines::of(text);
    let mut walker = Walker {
        x: Extractor::new(text),
        lines: &lines,
        docs: Vec::new(),
        bound: Vec::new(),
        annotation: false,
    };
    if let Some(module) = parsed.syntax().as_module() {
        walker.docstring(&module.body);
        walker.visit_body(&module.body);
    }
    let error = parsed.errors().first().map(|error| {
        let line = lines.line_of(error.location.start().to_usize());
        format!("doesn't parse at line {line}")
    });
    let comments = walker.comments(parsed.tokens());
    walker.x.finish(comments, error)
}

/// The walk of a file's tree.
struct Walker<'t, 'l> {
    x: Extractor<'t>,
    lines: &'l Lines,
    /// Each docstring: where it is, and its text.
    docs: Vec<(TextRange, String)>,
    /// The names each lambda and comprehension the walk is in binds, innermost last.
    bound: Vec<FxHashSet<String>>,
    /// Whether the walk is in an annotation, where a name is a type's.
    annotation: bool,
}

impl<'a> Visitor<'a> for Walker<'_, '_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if self.x.down() {
            self.stmt(stmt);
            self.x.up();
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if self.x.down() {
            self.expr(expr);
            self.x.up();
        }
    }

    fn visit_annotation(&mut self, expr: &'a Expr) {
        let outer = mem::replace(&mut self.annotation, true);
        self.visit_expr(expr);
        self.annotation = outer;
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let binds = match pattern {
            Pattern::MatchAs(ast::PatternMatchAs { name, .. })
            | Pattern::MatchStar(ast::PatternMatchStar { name, .. }) => name.as_ref(),
            Pattern::MatchMapping(ast::PatternMatchMapping { rest, .. }) => rest.as_ref(),
            Pattern::MatchValue(_)
            | Pattern::MatchSingleton(_)
            | Pattern::MatchSequence(_)
            | Pattern::MatchClass(_)
            | Pattern::MatchOr(_) => None,
        };
        if let Some(name) = binds {
            self.store(name.as_str(), name.range);
        }
        visitor::walk_pattern(self, pattern);
    }
}

impl<'t> Walker<'t, '_> {
    /// The source at `range`, as the part `role` of a construct: of the kind `kind`,
    /// holding `children`.
    fn part(&self, role: &str, kind: &str, range: TextRange, children: u32) -> Part {
        let written = self.text_of(range).trim_end();
        Part {
            role: role.to_owned(),
            node: kind.to_owned(),
            text: if written.contains('\n') {
                String::new()
            } else {
                squash(written)
            },
            children,
        }
    }

    fn span(&self, range: TextRange) -> Span {
        let line = self.lines.line_of(range.start().to_usize());
        let last = self.lines.line_of(range.end().to_usize());
        Span {
            line,
            lines: last.saturating_sub(line) + 1,
            bytes: (range.start().to_u32(), range.end().to_u32()),
        }
    }

    /// The lines from the one `name` is on to the end of `whole`: a declaration's, from
    /// its `def` or `class`, past its decorators.
    fn span_from(&self, name: TextRange, whole: TextRange) -> Span {
        self.span(TextRange::new(name.start(), whole.end()))
    }

    fn text_of(&self, range: TextRange) -> &'t str {
        &self.x.text[range]
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FunctionDef(function) => self.function(function),
            Stmt::ClassDef(class) => self.class(class),
            Stmt::Import(import) => self.import(import),
            Stmt::ImportFrom(import) => self.import_from(import),
            Stmt::Assign(assign) => {
                self.visit_expr(&assign.value);
                for target in &assign.targets {
                    self.store_target(target, assign.range);
                }
            }
            Stmt::AnnAssign(assign) => self.annotated(assign),
            Stmt::AugAssign(assign) => {
                self.visit_expr(&assign.value);
                if !matches!(&*assign.target, Expr::Name(_)) {
                    self.store_target(&assign.target, assign.range);
                }
            }
            Stmt::TypeAlias(alias) => self.type_alias(alias),
            Stmt::For(each) => self.within("for", stmt, |this| {
                this.visit_expr(&each.iter);
                this.store_target(&each.target, each.range);
                this.block(&each.body);
                this.block(&each.orelse);
            }),
            Stmt::While(each) => self.within("while", stmt, |this| {
                this.visit_expr(&each.test);
                this.block(&each.body);
                this.block(&each.orelse);
            }),
            Stmt::If(branch) => self.within("if", stmt, |this| this.branch(branch)),
            Stmt::With(with) => self.within("with", stmt, |this| this.with(with)),
            Stmt::Match(each) => self.within("match", stmt, |this| this.matching(each)),
            Stmt::Try(attempt) => self.within("try", stmt, |this| {
                this.block(&attempt.body);
                for handler in &attempt.handlers {
                    this.handler(handler);
                }
                this.block(&attempt.orelse);
                this.block(&attempt.finalbody);
            }),
            Stmt::Assert(_) => {
                self.x.site("assert", self.span(stmt.range()), Vec::new());
                visitor::walk_stmt(self, stmt);
            }
            Stmt::Global(_) => {
                self.x.site("global", self.span(stmt.range()), Vec::new());
            }
            Stmt::Nonlocal(_) => {
                self.x.site("nonlocal", self.span(stmt.range()), Vec::new());
            }
            Stmt::Return(_) | Stmt::Delete(_) | Stmt::Raise(_) | Stmt::Expr(_) => {
                visitor::walk_stmt(self, stmt);
            }
            Stmt::Pass(_) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    fn import(&mut self, import: &ast::StmtImport) {
        let line = self.span(import.range).line;
        for alias in &import.names {
            self.x.import(Import {
                path: dotted(alias.name.as_str()),
                alias: alias.asname.as_ref().map(ToString::to_string),
                is_static: false,
                level: 0,
                line,
            });
        }
    }

    /// `name: Type = value`: a declaration's type is its annotation.
    fn annotated(&mut self, assign: &ast::StmtAnnAssign) {
        self.visit_annotation(&assign.annotation);
        if let Some(value) = &assign.value {
            self.visit_expr(value);
        }
        let Expr::Name(name) = &*assign.target else {
            self.store_target(&assign.target, assign.range);
            return;
        };
        if let Some(decl) = self.store(name.id.as_str(), assign.range) {
            let ty = squash(self.text_of(assign.annotation.range()));
            self.x.decl_mut(decl).returns = Some(ty);
        }
    }

    fn type_alias(&mut self, alias: &ast::StmtTypeAlias) {
        if let Expr::Name(name) = &*alias.name
            && !self.x.in_body()
        {
            let span = self.span(alias.range);
            self.x.declare(DeclKind::TypeAlias, name.id.as_str(), span);
        }
        self.visit_annotation(&alias.value);
    }

    /// Records `stmt`, a statement that holds others, as the construct `kind`, and walks
    /// in it what `walk` walks: what's written in the statement is in it.
    fn within(&mut self, kind: &str, stmt: &Stmt, walk: impl FnOnce(&mut Self)) {
        let site = self.x.site(kind, self.span(stmt.range()), Vec::new());
        self.x.open(site);
        walk(self);
        self.x.close();
    }

    fn with(&mut self, with: &ast::StmtWith) {
        for item in &with.items {
            self.visit_expr(&item.context_expr);
            if let Some(vars) = &item.optional_vars {
                self.store_target(vars, item.range);
            }
        }
        self.block(&with.body);
    }

    fn branch(&mut self, branch: &ast::StmtIf) {
        self.visit_expr(&branch.test);
        self.block(&branch.body);
        // `elif` and `else` nest no deeper than their `if`.
        for clause in &branch.elif_else_clauses {
            if let Some(test) = &clause.test {
                self.visit_expr(test);
            }
            self.block(&clause.body);
        }
    }

    fn matching(&mut self, each: &ast::StmtMatch) {
        self.visit_expr(&each.subject);
        for case in &each.cases {
            self.x.deepen();
            self.visit_pattern(&case.pattern);
            if let Some(guard) = &case.guard {
                self.visit_expr(guard);
            }
            self.visit_body(&case.body);
            self.x.undeepen();
        }
    }

    /// Walks `body` one level of control flow deeper.
    fn block(&mut self, body: &[Stmt]) {
        if body.is_empty() {
            return;
        }
        self.x.deepen();
        self.visit_body(body);
        self.x.undeepen();
    }

    fn function(&mut self, function: &ast::StmtFunctionDef) {
        // Decorators and defaults are evaluated where the function is defined.
        for decorator in &function.decorator_list {
            self.visit_expr(&decorator.expression);
        }
        let params = Params::of(&function.parameters);
        for param in &params.all {
            if let Some(default) = param.default {
                self.visit_expr(default);
            }
        }
        let name = function.name.as_str();
        let kind = match self.x.scope_kind() {
            Some(kind) if kind.is_type() && name == "__init__" => DeclKind::Constructor,
            Some(kind) if kind.is_type() => DeclKind::Method,
            Some(_) | None => DeclKind::Function,
        };
        let decl = self.x.declare(
            kind,
            name,
            self.span_from(function.name.range, function.range),
        );
        self.decorators(decl, &function.decorator_list);
        if function.is_async {
            self.x.decl_mut(decl).modifiers.push("async".to_owned());
        }
        if let Some(returns) = &function.returns {
            let ty = squash(self.text_of(returns.range()));
            self.x.decl_mut(decl).returns = Some(ty);
        }
        self.x.enter(decl, Binds::Locals);
        for param in &params.all {
            let ty = param
                .parameter
                .annotation
                .as_ref()
                .map_or("", |annotation| self.text_of(annotation.range()));
            let name = param.parameter.name.as_str();
            self.x.param(decl, &format!("{}{name}", param.prefix), ty);
            self.x.bind(name);
            if let Some(annotation) = &param.parameter.annotation {
                self.visit_annotation(annotation);
            }
            if let Some(default) = &param.default {
                let value = self.part("value", expr_kind(default), default.range(), 0);
                self.x
                    .site("default", self.span(param.parameter.range), vec![value]);
            }
        }
        if let Some(returns) = &function.returns {
            self.visit_annotation(returns);
        }
        let body = self.docstring(&function.body);
        let mut parts = vec![Part {
            role: "body".to_owned(),
            node: "block".to_owned(),
            text: String::new(),
            children: u32::try_from(body.len()).unwrap_or(u32::MAX),
        }];
        if let Some(first) = body.first() {
            parts.push(self.part("first", stmt_kind(first), first.range(), 0));
        }
        self.x
            .site("function_body", self.span(function.name.range), parts);
        self.visit_body(body);
        self.x.leave();
    }

    fn class(&mut self, class: &ast::StmtClassDef) {
        for decorator in &class.decorator_list {
            self.visit_expr(&decorator.expression);
        }
        let decl = self.x.declare(
            DeclKind::Class,
            class.name.as_str(),
            self.span_from(class.name.range, class.range),
        );
        self.decorators(decl, &class.decorator_list);
        self.x.enter(decl, Binds::Members);
        if let Some(arguments) = &class.arguments {
            for base in &arguments.args {
                self.base(base);
            }
            for keyword in &arguments.keywords {
                self.visit_expr(&keyword.value);
            }
        }
        let body = self.docstring(&class.body);
        self.visit_body(body);
        self.x.leave();
    }

    /// A class's base, `Base` or `pkg.Base` (with `Generic[T]`'s arguments as types).
    fn base(&mut self, base: &Expr) {
        let (named, arguments) = match base {
            Expr::Subscript(subscript) => (&*subscript.value, Some(&*subscript.slice)),
            Expr::Name(_) | Expr::Attribute(_) => (base, None),
            other => {
                self.visit_expr(other);
                return;
            }
        };
        match chain(named) {
            Some(path) => self.name(path, NameUse::Inherit, base.range()),
            None => self.visit_expr(named),
        }
        if let Some(arguments) = arguments {
            self.visit_annotation(arguments);
        }
    }

    fn decorators(&mut self, decl: DeclIx, decorators: &[ast::Decorator]) {
        for decorator in decorators {
            let written = squash(self.text_of(decorator.range));
            self.x.decl_mut(decl).modifiers.push(written);
        }
    }

    fn import_from(&mut self, import: &ast::StmtImportFrom) {
        let module = import
            .module
            .as_ref()
            .map_or_else(Vec::new, |module| dotted(module.as_str()));
        let span = self.span(import.range);
        for alias in &import.names {
            let name = alias.name.as_str();
            if name == "*" {
                let from = Part {
                    role: "module".to_owned(),
                    node: "module".to_owned(),
                    text: format!("{}{}", ".".repeat(import.level as usize), module.join(".")),
                    children: 0,
                };
                self.x.site("star_import", span, vec![from]);
                self.x.import(Import {
                    path: module.clone(),
                    alias: None,
                    is_static: true,
                    level: import.level,
                    line: span.line,
                });
                continue;
            }
            let mut path = module.clone();
            path.push(name.to_owned());
            let bound = alias.asname.as_ref().map_or(name, |asname| asname.as_str());
            self.x.import(Import {
                path,
                alias: Some(bound.to_owned()),
                is_static: false,
                level: import.level,
                line: span.line,
            });
        }
    }

    fn handler(&mut self, handler: &ExceptHandler) {
        let ExceptHandler::ExceptHandler(handler) = handler;
        self.x.deepen();
        let span = self.span(handler.range);
        let mut parts = Vec::new();
        if let Some(caught) = &handler.type_ {
            let types = match &**caught {
                Expr::Tuple(tuple) => tuple.elts.iter().collect(),
                caught => vec![caught],
            };
            for ty in types {
                parts.push(self.part("type", expr_kind(ty), ty.range(), 0));
            }
        }
        for statement in &handler.body {
            parts.push(self.part("statement", stmt_kind(statement), statement.range(), 0));
        }
        let site = self.x.site("except", span, parts);
        self.x.open(site);
        if let Some(caught) = &handler.type_ {
            self.visit_expr(caught);
        }
        if let Some(name) = &handler.name {
            self.store(name.as_str(), name.range);
        }
        self.visit_body(&handler.body);
        self.x.close();
        self.x.undeepen();
    }

    /// Assigns `target`: a name is bound or declared, what an attribute or a subscript is
    /// of is read.
    fn store_target(&mut self, target: &Expr, range: TextRange) {
        match target {
            Expr::Name(name) => {
                self.store(name.id.as_str(), range);
            }
            Expr::Tuple(ast::ExprTuple { elts, .. }) | Expr::List(ast::ExprList { elts, .. }) => {
                for element in elts {
                    self.store_target(element, range);
                }
            }
            Expr::Starred(starred) => self.store_target(&starred.value, range),
            Expr::Attribute(attribute) => self.visit_expr(&attribute.value),
            Expr::Subscript(subscript) => {
                self.visit_expr(&subscript.value);
                self.visit_expr(&subscript.slice);
            }
            other => self.visit_expr(other),
        }
    }

    /// Assigns `name`: a local in a function, a lambda or a comprehension; else a
    /// declaration of the module (a variable) or the class (a field) the walk is in.
    fn store(&mut self, name: &str, range: TextRange) -> Option<DeclIx> {
        if let Some(bound) = self.bound.last_mut() {
            bound.insert(name.to_owned());
            return None;
        }
        if self.x.in_body() {
            self.x.bind(name);
            return None;
        }
        let kind = if self.x.scope_kind().is_some_and(DeclKind::is_type) {
            DeclKind::Field
        } else {
            DeclKind::Variable
        };
        Some(self.x.declare(kind, name, self.span(range)))
    }

    fn is_local(&self, name: &str) -> bool {
        self.x.is_local(name) || self.bound.iter().any(|bound| bound.contains(name))
    }

    /// What a name is used as where the walk is: a type's in an annotation.
    const fn used(&self, kind: NameUse) -> NameUse {
        if self.annotation { NameUse::Type } else { kind }
    }

    /// A name read, `x` or `x.y.z`: the project's or outside it, unless it's a local's
    /// (a method of one, called, is resolved by its name). `self.x` and `cls.x` are the
    /// class's.
    fn name(&mut self, path: Vec<String>, kind: NameUse, range: TextRange) {
        let span = self.span(range);
        let root = path[0].as_str();
        if matches!(root, "self" | "cls") && self.x.in_body() {
            if path.len() > 1 {
                self.x.name_ref(path, kind, Unknown::Member, span);
            }
            return;
        }
        if self.is_local(root) {
            if kind == NameUse::Call
                && let [_, .., last] = path.as_slice()
            {
                self.x.member_call(last, span);
            }
            return;
        }
        self.x.name_ref(path, kind, Unknown::Outside, span);
    }

    fn expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Name(name) => match name.ctx {
                ExprContext::Load => {
                    let kind = self.used(NameUse::Value);
                    self.name(vec![name.id.to_string()], kind, name.range);
                }
                ExprContext::Store => {
                    self.store(name.id.as_str(), name.range);
                }
                ExprContext::Del | ExprContext::Invalid => {}
            },
            Expr::Attribute(attribute) => match chain(expr) {
                Some(path) => {
                    let kind = self.used(NameUse::Value);
                    self.name(path, kind, attribute.range);
                }
                None => self.visit_expr(&attribute.value),
            },
            Expr::Call(call) => self.call(call),
            Expr::Lambda(lambda) => {
                let mut bound = FxHashSet::default();
                if let Some(parameters) = &lambda.parameters {
                    for param in Params::of(parameters).all {
                        if let Some(default) = param.default {
                            self.visit_expr(default);
                        }
                        bound.insert(param.parameter.name.to_string());
                    }
                }
                self.bound.push(bound);
                self.visit_expr(&lambda.body);
                self.bound.pop();
            }
            Expr::ListComp(ast::ExprListComp {
                elt, generators, ..
            })
            | Expr::SetComp(ast::ExprSetComp {
                elt, generators, ..
            })
            | Expr::Generator(ast::ExprGenerator {
                elt, generators, ..
            }) => self.comprehension(generators, &[&**elt]),
            Expr::DictComp(comprehension) => {
                let key = comprehension.key.as_deref();
                let made: Vec<&Expr> = key.into_iter().chain([&*comprehension.value]).collect();
                self.comprehension(&comprehension.generators, &made);
            }
            Expr::Named(named) => {
                self.visit_expr(&named.value);
                self.store_target(&named.target, named.range);
            }
            other => visitor::walk_expr(self, other),
        }
    }

    /// A comprehension: its targets are its own, and what it makes reads them.
    fn comprehension(&mut self, generators: &[ast::Comprehension], made: &[&Expr]) {
        self.bound.push(FxHashSet::default());
        for generator in generators {
            self.visit_expr(&generator.iter);
            self.store_target(&generator.target, generator.range);
            for condition in &generator.ifs {
                self.visit_expr(condition);
            }
        }
        for expr in made {
            self.visit_expr(expr);
        }
        self.bound.pop();
    }

    fn call(&mut self, call: &ast::ExprCall) {
        let span = self.span(call.range());
        if let Some(callee) = callee(&call.func) {
            for keyword in &call.arguments.keywords {
                if let Some(label) = &keyword.arg {
                    self.x.argument(&callee, label.as_str(), span);
                }
            }
            let given = call.arguments.args.len() + call.arguments.keywords.len();
            self.x
                .callee(callee, u32::try_from(given).unwrap_or(u32::MAX), span);
        }
        match (&*call.func, chain(&call.func)) {
            (_, Some(path)) => {
                let kind = self.used(NameUse::Call);
                self.name(path, kind, call.func.range());
            }
            // `make().save()`: a method of a value, by its name.
            (Expr::Attribute(attribute), None) => {
                self.x.member_call(attribute.attr.as_str(), span);
                self.visit_expr(&attribute.value);
            }
            (other, None) => self.visit_expr(other),
        }
        self.visit_arguments(&call.arguments);
    }

    /// Records `body`'s docstring, if it has one, and returns what comes after it.
    fn docstring<'b>(&mut self, body: &'b [Stmt]) -> &'b [Stmt] {
        if let Some(Stmt::Expr(statement)) = body.first()
            && let Expr::StringLiteral(string) = &*statement.value
        {
            self.docs
                .push((string.range, string.value.to_str().to_owned()));
            return &body[1..];
        }
        body
    }

    /// Every comment of the file, `#` and docstrings, in order.
    fn comments(&mut self, tokens: &Tokens) -> Vec<Comment> {
        let text = self.x.text;
        let spans: Vec<Range<usize>> = tokens
            .iter()
            .filter(|token| token.kind() == TokenKind::Comment)
            .map(|token| token.start().to_usize()..token.end().to_usize())
            .collect();
        let mut all: Vec<Comment> = spans
            .iter()
            .enumerate()
            .map(|(at, span)| Comment {
                kind: CommentKind::Line,
                text: text[span.clone()].trim_start_matches('#').trim().to_owned(),
                line: self.lines.line_of(span.start),
                placement: comments::placement(text, &spans, at),
            })
            .collect();
        for (range, doc) in mem::take(&mut self.docs) {
            let lines: Vec<&str> = doc.lines().map(str::trim).collect();
            all.push(Comment {
                kind: CommentKind::Doc,
                text: lines.join("\n").trim().to_owned(),
                line: self.lines.line_of(range.start().to_usize()),
                placement: Placement::default(),
            });
        }
        all.sort_by_key(|comment| comment.line);
        all
    }
}

/// A function's or a lambda's parameters, in order, each with what's written before
/// its name (`*`, `**`) and its default.
struct Params<'p> {
    all: Vec<Param<'p>>,
}

struct Param<'p> {
    prefix: &'static str,
    parameter: &'p Parameter,
    default: Option<&'p Expr>,
}

impl<'p> Params<'p> {
    fn of(parameters: &'p ast::Parameters) -> Self {
        let defaulted = |param: &'p ParameterWithDefault| Param {
            prefix: "",
            parameter: &param.parameter,
            default: param.default.as_deref(),
        };
        let variadic = |prefix, parameter: &'p Parameter| Param {
            prefix,
            parameter,
            default: None,
        };
        let mut all: Vec<Param<'p>> = parameters.posonlyargs.iter().map(defaulted).collect();
        all.extend(parameters.args.iter().map(defaulted));
        all.extend(parameters.vararg.as_deref().map(|p| variadic("*", p)));
        all.extend(parameters.kwonlyargs.iter().map(defaulted));
        all.extend(parameters.kwarg.as_deref().map(|p| variadic("**", p)));
        Self { all }
    }
}

/// `a.b.c`'s names, if it's a chain of them: `["a", "b", "c"]`.
fn chain(expr: &Expr) -> Option<Vec<String>> {
    match expr {
        Expr::Name(name) => Some(vec![name.id.to_string()]),
        Expr::Attribute(attribute) => {
            let mut path = chain(&attribute.value)?;
            path.push(attribute.attr.to_string());
            Some(path)
        }
        _ => None,
    }
}

/// A call's callee, as written: `print`, `self.save`, `os.path.join`, or `.save` on a
/// value that isn't a name.
fn callee(func: &Expr) -> Option<String> {
    if let Some(path) = chain(func) {
        return Some(path.join("."));
    }
    match func {
        Expr::Attribute(attribute) => Some(format!(".{}", attribute.attr)),
        _ => None,
    }
}

fn dotted(name: &str) -> Vec<String> {
    name.split('.').map(str::to_owned).collect()
}

/// An expression's kind, as Ruff names it: `name`, `call`, `list`, `list_comp`.
fn expr_kind(expr: &Expr) -> &'static str {
    match expr {
        Expr::Name(_) => "name",
        Expr::Attribute(_) => "attribute",
        Expr::Call(_) => "call",
        Expr::List(_) => "list",
        Expr::Dict(_) => "dict",
        Expr::Set(_) => "set",
        Expr::Tuple(_) => "tuple",
        Expr::ListComp(_) => "list_comp",
        Expr::DictComp(_) => "dict_comp",
        Expr::SetComp(_) => "set_comp",
        Expr::Generator(_) => "generator",
        Expr::StringLiteral(_) => "string",
        Expr::NumberLiteral(_) => "number",
        Expr::BooleanLiteral(_) => "boolean",
        Expr::NoneLiteral(_) => "none",
        Expr::EllipsisLiteral(_) => "ellipsis",
        Expr::Lambda(_) => "lambda",
        _ => "other",
    }
}

/// A statement's kind, as Ruff names it: `pass`, `expr`, `raise`, `return`.
fn stmt_kind(stmt: &Stmt) -> &'static str {
    match stmt {
        Stmt::Pass(_) => "pass",
        Stmt::Expr(_) => "expr",
        Stmt::Raise(_) => "raise",
        Stmt::Return(_) => "return",
        Stmt::Assign(_) | Stmt::AugAssign(_) | Stmt::AnnAssign(_) => "assign",
        Stmt::If(_) => "if",
        Stmt::For(_) => "for",
        Stmt::While(_) => "while",
        Stmt::Try(_) => "try",
        Stmt::With(_) => "with",
        Stmt::FunctionDef(_) => "function",
        Stmt::ClassDef(_) => "class",
        Stmt::Import(_) | Stmt::ImportFrom(_) => "import",
        _ => "other",
    }
}
