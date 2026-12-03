//! Verse parser, summary builder, and `verse:*` AST fact emitter.

use std::sync::Arc;

use datafox::{FactId, NumberedFactsBuilder};
use rustc_hash::FxHashMap;
use semguard_lang::NumberedFile;
use semguard_lang::ast::{MAX_TEXT, emit_header};
use semguard_lang::summary::{
    Comment, Decl, DeclKind, FileSummary, Import, NameRef, NameUse, Unknown,
};

use crate::Verse;
use crate::scan::scan_and_strip;

/// A parsed `.verse` file kept between Step 1 and Step 3.
#[derive(Debug)]
pub struct ParsedVerse {
    total_lines: u32,
    nodes: Vec<AstNode>,
    comments: Vec<Comment>,
    imports: Vec<ParsedImport>,
}

#[derive(Debug, Clone, Copy)]
enum NodeKind {
    UsingDirective,
    ModuleDef,
    ClassDef,
    StructDef,
    InterfaceDef,
    EnumDef,
    VarDef,
    FunctionDef,
    IfExpr,
    ElseClause,
    ForExpr,
    LoopExpr,
    CaseExpr,
    BlockExpr,
    SyncExpr,
    RaceExpr,
    RushExpr,
    BranchExpr,
    SpawnExpr,
    DeferExpr,
    EmptyBlock,
    Statement,
}

impl NodeKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::UsingDirective => "using_directive",
            Self::ModuleDef => "module_definition",
            Self::ClassDef => "class_definition",
            Self::StructDef => "struct_definition",
            Self::InterfaceDef => "interface_definition",
            Self::EnumDef => "enum_definition",
            Self::VarDef => "var_definition",
            Self::FunctionDef => "function_definition",
            Self::IfExpr => "if_expression",
            Self::ElseClause => "else_clause",
            Self::ForExpr => "for_expression",
            Self::LoopExpr => "loop_expression",
            Self::CaseExpr => "case_expression",
            Self::BlockExpr => "block_expression",
            Self::SyncExpr => "sync_expression",
            Self::RaceExpr => "race_expression",
            Self::RushExpr => "rush_expression",
            Self::BranchExpr => "branch_expression",
            Self::SpawnExpr => "spawn_expression",
            Self::DeferExpr => "defer_expression",
            Self::EmptyBlock => "empty_block",
            Self::Statement => "statement",
        }
    }
}

#[derive(Debug)]
struct AstNode {
    id: u32,
    parent: u32,
    kind: NodeKind,
    field: &'static str,
    name: Option<String>,
    decl_kind: Option<DeclKind>,
    line: u32,
    end_line: u32,
    text: String,
    calls: Vec<CallSite>,
}

struct NodeSpec {
    kind: NodeKind,
    field: &'static str,
    name: Option<String>,
    decl_kind: Option<DeclKind>,
    line: u32,
    text: String,
}

#[derive(Default)]
struct FactRows {
    nodes: Vec<FactId>,
    parents: Vec<FactId>,
    texts: Vec<FactId>,
    decl_nodes: Vec<FactId>,
}

#[derive(Debug)]
struct CallSite {
    callee: String,
    args: String,
    line: u32,
}

#[derive(Debug)]
struct ParsedImport {
    path: Vec<String>,
    line: u32,
}

struct ScopeFrame {
    node_id: u32,
    indent: usize,
    brace_depth: i32,
    is_brace_block: bool,
}

struct TypeDecl {
    name: String,
    node_kind: NodeKind,
    decl_kind: DeclKind,
}

const CONTROL_KEYWORDS: &[(&str, NodeKind)] = &[
    ("if", NodeKind::IfExpr),
    ("else", NodeKind::ElseClause),
    ("for", NodeKind::ForExpr),
    ("loop", NodeKind::LoopExpr),
    ("case", NodeKind::CaseExpr),
    ("block", NodeKind::BlockExpr),
    ("sync", NodeKind::SyncExpr),
    ("race", NodeKind::RaceExpr),
    ("rush", NodeKind::RushExpr),
    ("branch", NodeKind::BranchExpr),
    ("spawn", NodeKind::SpawnExpr),
    ("defer", NodeKind::DeferExpr),
];

impl ParsedVerse {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let scanned = scan_and_strip(text);
        let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
        let mut parser = Parser {
            nodes: Vec::new(),
            imports: Vec::new(),
            stack: Vec::new(),
            next_id: 2,
            brace_depth: 0,
        };
        parser.parse_lines(&scanned.stripped);
        parser.close_remaining(total_lines);
        Self {
            total_lines,
            nodes: parser.nodes,
            comments: scanned.comments,
            imports: parser.imports,
        }
    }
}

struct Parser {
    nodes: Vec<AstNode>,
    imports: Vec<ParsedImport>,
    stack: Vec<ScopeFrame>,
    next_id: u32,
    brace_depth: i32,
}

impl Parser {
    fn parse_lines(&mut self, stripped: &str) {
        let mut prev_code_line = 1u32;
        for (idx, raw) in stripped.lines().enumerate() {
            let line_no = u32::try_from(idx + 1).unwrap_or(u32::MAX);
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let indent = leading_spaces(raw);
            self.pop_indent_scopes(indent, prev_code_line);
            self.handle_line(trimmed, indent, line_no);
            let delta = brace_delta(trimmed);
            self.brace_depth = (self.brace_depth + delta).max(0);
            self.pop_brace_scopes(line_no);
            prev_code_line = line_no;
        }
    }

    fn current_parent(&self) -> u32 {
        self.stack.last().map_or(1, |f| f.node_id)
    }

    fn pop_indent_scopes(&mut self, indent: usize, end_line: u32) {
        while let Some(top) = self.stack.last() {
            if top.is_brace_block || indent > top.indent {
                break;
            }
            let node_id = top.node_id;
            self.stack.pop();
            self.set_end_line(node_id, end_line);
        }
    }

    fn pop_brace_scopes(&mut self, line_no: u32) {
        while let Some(top) = self.stack.last() {
            if !top.is_brace_block || self.brace_depth > top.brace_depth {
                break;
            }
            let node_id = top.node_id;
            self.stack.pop();
            self.set_end_line(node_id, line_no);
        }
    }

    fn close_remaining(&mut self, end_line: u32) {
        while let Some(top) = self.stack.pop() {
            self.set_end_line(top.node_id, end_line);
        }
    }

    fn set_end_line(&mut self, node_id: u32, end_line: u32) {
        if let Some(node) = self.nodes.iter_mut().rev().find(|n| n.id == node_id) {
            node.end_line = node.end_line.max(end_line);
        }
    }

    fn push_node(&mut self, spec: NodeSpec) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let parent = self.current_parent();
        self.nodes.push(AstNode {
            id,
            parent,
            kind: spec.kind,
            field: spec.field,
            name: spec.name,
            decl_kind: spec.decl_kind,
            line: spec.line,
            end_line: spec.line,
            text: spec.text,
            calls: Vec::new(),
        });
        id
    }

    fn maybe_open_scope(&mut self, node_id: u32, trimmed: &str, indent: usize) {
        let opens_colon = trimmed.ends_with(':') || trimmed.ends_with('=');
        let opens_brace = brace_delta(trimmed) > 0;
        if opens_brace {
            self.stack.push(ScopeFrame {
                node_id,
                indent,
                brace_depth: self.brace_depth,
                is_brace_block: true,
            });
        } else if opens_colon {
            self.stack.push(ScopeFrame {
                node_id,
                indent,
                brace_depth: self.brace_depth,
                is_brace_block: false,
            });
        }
    }

    fn handle_line(&mut self, trimmed: &str, indent: usize, line: u32) {
        if let Some(path) = parse_using(trimmed) {
            self.imports.push(ParsedImport { path, line });
            self.push_node(NodeSpec {
                kind: NodeKind::UsingDirective,
                field: "item",
                name: None,
                decl_kind: None,
                line,
                text: trimmed.to_owned(),
            });
            return;
        }
        if let Some(decl) = parse_type_or_module(trimmed) {
            let id = self.push_node(NodeSpec {
                kind: decl.node_kind,
                field: "item",
                name: Some(decl.name),
                decl_kind: Some(decl.decl_kind),
                line,
                text: trimmed.to_owned(),
            });
            self.attach_empty_block_if_present(id, trimmed, line);
            self.maybe_open_scope(id, trimmed, indent);
            return;
        }
        if let Some(name) = parse_var_decl(trimmed) {
            let id = self.push_node(NodeSpec {
                kind: NodeKind::VarDef,
                field: "statement",
                name: Some(name),
                decl_kind: None,
                line,
                text: trimmed.to_owned(),
            });
            self.record_calls(id, trimmed, line);
            return;
        }
        if let Some(name) = parse_function_decl(trimmed) {
            let decl_kind = self.function_decl_kind();
            let id = self.push_node(NodeSpec {
                kind: NodeKind::FunctionDef,
                field: "item",
                name: Some(name),
                decl_kind: Some(decl_kind),
                line,
                text: trimmed.to_owned(),
            });
            self.attach_empty_block_if_present(id, trimmed, line);
            self.record_calls_after_equals(id, trimmed, line);
            self.maybe_open_scope(id, trimmed, indent);
            return;
        }
        if let Some(kind) = parse_control_keyword(trimmed) {
            let id = self.push_node(NodeSpec {
                kind,
                field: "statement",
                name: None,
                decl_kind: None,
                line,
                text: trimmed.to_owned(),
            });
            self.attach_empty_block_if_present(id, trimmed, line);
            self.record_calls(id, trimmed, line);
            self.maybe_open_scope(id, trimmed, indent);
            return;
        }
        let id = self.push_node(NodeSpec {
            kind: NodeKind::Statement,
            field: "statement",
            name: None,
            decl_kind: None,
            line,
            text: trimmed.to_owned(),
        });
        self.record_calls(id, trimmed, line);
    }

    fn function_decl_kind(&self) -> DeclKind {
        let parent = self.current_parent();
        let in_type = self.nodes.iter().rev().any(|n| {
            n.id == parent
                && matches!(
                    n.decl_kind,
                    Some(DeclKind::Class | DeclKind::Struct | DeclKind::Interface)
                )
        });
        if in_type {
            DeclKind::Method
        } else {
            DeclKind::Function
        }
    }

    fn attach_empty_block_if_present(&mut self, parent_id: u32, trimmed: &str, line: u32) {
        if has_empty_braces(trimmed) {
            let id = self.next_id;
            self.next_id += 1;
            self.nodes.push(AstNode {
                id,
                parent: parent_id,
                kind: NodeKind::EmptyBlock,
                field: "body",
                name: None,
                decl_kind: None,
                line,
                end_line: line,
                text: "{}".to_owned(),
                calls: Vec::new(),
            });
        }
    }

    fn record_calls(&mut self, owner_id: u32, text: &str, line: u32) {
        let calls = extract_calls(text, line);
        if let Some(node) = self.nodes.iter_mut().rev().find(|n| n.id == owner_id) {
            node.calls.extend(calls);
        }
    }

    fn record_calls_after_equals(&mut self, owner_id: u32, trimmed: &str, line: u32) {
        if let Some((_, rhs)) = trimmed.split_once('=') {
            self.record_calls(owner_id, rhs, line);
        }
    }
}

fn leading_spaces(raw: &str) -> usize {
    raw.bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .map(|b| if b == b'\t' { 4 } else { 1 })
        .sum()
}

fn brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut in_str = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
        } else if in_str && bytes[i] == b'\\' {
            i += 1;
        } else if !in_str {
            if bytes[i] == b'{' {
                delta += 1;
            } else if bytes[i] == b'}' {
                delta -= 1;
            }
        }
        i += 1;
    }
    delta
}

fn has_empty_braces(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if in_str {
            i += if bytes[i] == b'\\' { 2 } else { 1 };
            continue;
        }
        if bytes[i] == b'{' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes.get(j) == Some(&b'}') {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn parse_using(trimmed: &str) -> Option<Vec<String>> {
    let rest = trimmed.strip_prefix("using")?.trim_start();
    let inner = rest.strip_prefix('{')?.split('}').next()?.trim();
    let parts: Vec<String> = inner
        .split(['/', '.'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if parts.is_empty() { None } else { Some(parts) }
}

fn parse_type_or_module(trimmed: &str) -> Option<TypeDecl> {
    let (lhs, rhs) = trimmed.split_once(":=")?;
    let rhs = rhs.trim();
    let (node_kind, decl_kind) = if starts_with_keyword(rhs, "module") {
        (NodeKind::ModuleDef, DeclKind::Module)
    } else if starts_with_keyword(rhs, "class") {
        (NodeKind::ClassDef, DeclKind::Class)
    } else if starts_with_keyword(rhs, "struct") {
        (NodeKind::StructDef, DeclKind::Struct)
    } else if starts_with_keyword(rhs, "interface") {
        (NodeKind::InterfaceDef, DeclKind::Interface)
    } else if starts_with_keyword(rhs, "enum") {
        (NodeKind::EnumDef, DeclKind::Enum)
    } else {
        return None;
    };
    let name = leading_ident(lhs.trim())?.to_owned();
    Some(TypeDecl {
        name,
        node_kind,
        decl_kind,
    })
}

fn parse_var_decl(trimmed: &str) -> Option<String> {
    let rest = strip_keyword(trimmed, "var")?;
    Some(leading_ident(rest)?.to_owned())
}

fn parse_function_decl(trimmed: &str) -> Option<String> {
    if parse_control_keyword(trimmed).is_some()
        || starts_with_keyword(trimmed, "set")
        || starts_with_keyword(trimmed, "return")
        || starts_with_keyword(trimmed, "var")
    {
        return None;
    }
    let name = leading_ident(trimmed)?;
    let mut rest = trimmed[name.len()..].trim_start();
    rest = skip_specifiers(rest);
    if !rest.starts_with('(') {
        return None;
    }
    let after_params = skip_balanced_parens(rest)?;
    let after_effects = skip_specifiers(after_params.trim_start());
    if after_effects.starts_with(':') {
        Some(name.to_owned())
    } else {
        None
    }
}

fn parse_control_keyword(trimmed: &str) -> Option<NodeKind> {
    for &(kw, kind) in CONTROL_KEYWORDS {
        if starts_with_keyword(trimmed, kw) {
            return Some(kind);
        }
    }
    None
}

fn starts_with_keyword(text: &str, kw: &str) -> bool {
    strip_keyword(text, kw).is_some()
}

fn strip_keyword<'a>(text: &'a str, kw: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(kw)?;
    match rest.as_bytes().first() {
        None => Some(rest),
        Some(b) if !b.is_ascii_alphanumeric() && *b != b'_' => Some(rest.trim_start()),
        _ => None,
    }
}

fn leading_ident(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    if !first.is_ascii_alphabetic() && first != b'_' {
        return None;
    }
    let end = bytes
        .iter()
        .position(|b| !b.is_ascii_alphanumeric() && *b != b'_')
        .unwrap_or(bytes.len());
    Some(&text[..end])
}

fn skip_specifiers(mut text: &str) -> &str {
    while let Some(rest) = text.strip_prefix('<') {
        let Some(end) = rest.find('>') else {
            break;
        };
        text = rest[end + 1..].trim_start();
    }
    text
}

fn skip_balanced_parens(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
        } else if in_str && bytes[i] == b'\\' {
            i += 1;
        } else if !in_str {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&text[i + 1..]);
                }
            }
        }
        i += 1;
    }
    None
}

fn extract_calls(text: &str, line: u32) -> Vec<CallSite> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if in_str {
            i += if bytes[i] == b'\\' { 2 } else { 1 };
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &text[start..i];
            let open = bytes.get(i).copied();
            if matches!(open, Some(b'(' | b'[')) && !is_non_call_keyword(ident) {
                let close = if open == Some(b'(') { b')' } else { b']' };
                let args = slice_call_args(&text[i..], open.unwrap_or(b'('), close);
                out.push(CallSite {
                    callee: ident.to_owned(),
                    args,
                    line,
                });
            }
            continue;
        }
        i += 1;
    }
    out
}

fn is_non_call_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "if" | "for" | "case" | "class" | "struct" | "enum" | "interface" | "module" | "tuple"
    )
}

fn slice_call_args(text: &str, open: u8, close: u8) -> String {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
        } else if in_str && bytes[i] == b'\\' {
            i += 1;
        } else if !in_str {
            if bytes[i] == open {
                depth += 1;
            } else if bytes[i] == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return text[1..i].trim().to_owned();
                }
            }
        }
        i += 1;
    }
    String::new()
}

pub fn summarize(parsed: &ParsedVerse) -> FileSummary {
    let mut summary = FileSummary {
        comments: parsed.comments.clone(),
        ..FileSummary::default()
    };
    for imp in &parsed.imports {
        summary.imports.push(Import {
            path: imp.path.clone(),
            alias: None,
            is_static: false,
            level: 0,
            line: imp.line,
        });
    }
    let mut node_to_decl: FxHashMap<u32, u32> = FxHashMap::default();
    for node in &parsed.nodes {
        let Some(decl_kind) = node.decl_kind else {
            continue;
        };
        let Some(name) = &node.name else {
            continue;
        };
        let parent_decl = node_to_decl.get(&node.parent).copied();
        let decl_id = u32::try_from(summary.decls.len()).unwrap_or(u32::MAX);
        let span_lines = node.end_line.saturating_sub(node.line).saturating_add(1);
        summary.decls.push(Decl {
            kind: decl_kind,
            name: name.clone(),
            parent: parent_decl,
            namespace: None,
            line: node.line,
            lines: span_lines,
            bytes: (node.line, node.end_line),
            modifiers: Vec::new(),
            params: Vec::new(),
            returns: None,
        });
        node_to_decl.insert(node.id, decl_id);
    }
    for node in &parsed.nodes {
        let scope = node_to_decl
            .get(&node.id)
            .or_else(|| node_to_decl.get(&node.parent))
            .copied();
        for call in &node.calls {
            summary.refs.push(NameRef {
                scope,
                path: vec![call.callee.clone()],
                kind: NameUse::Call,
                unknown: Unknown::Outside,
                line: call.line,
            });
        }
    }
    summary
}

pub fn numbered(path: &str, summary: &FileSummary, parsed: &ParsedVerse) -> NumberedFile {
    let mut builder = NumberedFactsBuilder::new();
    let header = emit_header::<Verse>(&mut builder, path, summary);
    let mut rows = FactRows::default();

    let root = builder.u32(1);
    let root_kind = builder.str("program");
    let one = builder.u32(1);
    let total = builder.u32(parsed.total_lines);
    let top_count = builder.u32(u32::try_from(parsed.nodes.len()).unwrap_or(u32::MAX));
    rows.nodes
        .extend_from_slice(&[root, root_kind, one, total, top_count]);
    rows.decl_nodes.extend_from_slice(&[header.file_num, root]);

    let mut decl_sym_by_key: FxHashMap<(&str, u32), FactId> = FxHashMap::default();
    for (decl, &sym) in summary.decls.iter().zip(&header.decl_nums) {
        decl_sym_by_key.insert((&decl.name, decl.line), sym);
    }

    let mut next_call_id = parsed
        .nodes
        .iter()
        .map(|n| n.id)
        .max()
        .unwrap_or(1)
        .saturating_add(1);
    let mut child_idx: FxHashMap<u32, u32> = FxHashMap::default();

    for node in &parsed.nodes {
        let id = builder.u32(node.id);
        let kind = builder.str(node.kind.as_str());
        let line = builder.u32(node.line);
        let end_line = builder.u32(node.end_line);
        let child_n = builder.u32(u32::try_from(node.calls.len()).unwrap_or(u32::MAX));
        rows.nodes
            .extend_from_slice(&[id, kind, line, end_line, child_n]);

        let parent = builder.u32(node.parent);
        let field = builder.str(node.field);
        let slot = child_idx.entry(node.parent).or_insert(0);
        let pos = builder.u32(*slot);
        *slot += 1;
        rows.parents.extend_from_slice(&[id, parent, field, pos]);

        let snippet: Arc<str> = Arc::from(node.text.as_str());
        if snippet.len() <= MAX_TEXT {
            let t = builder.str(&snippet);
            rows.texts.extend_from_slice(&[id, t]);
        }
        if let Some(name) = &node.name
            && let Some(&sym) = decl_sym_by_key.get(&(name.as_str(), node.line))
        {
            rows.decl_nodes.extend_from_slice(&[sym, id]);
        }
        emit_calls(&mut builder, id, &node.calls, &mut next_call_id, &mut rows);
    }

    builder.extend_rows(header.rels.of("node"), 5, &rows.nodes);
    builder.extend_rows(header.rels.of("parent"), 4, &rows.parents);
    builder.extend_rows(header.rels.of("text"), 2, &rows.texts);
    builder.extend_rows(header.rels.of("decl_node"), 2, &rows.decl_nodes);

    (builder.finish(), header.definitions)
}

fn emit_calls(
    builder: &mut NumberedFactsBuilder,
    owner: FactId,
    calls: &[CallSite],
    next_id: &mut u32,
    rows: &mut FactRows,
) {
    let call_kind = builder.str("call_expression");
    let callee_kind = builder.str("identifier");
    let args_kind = builder.str("arguments");
    let f_call = builder.str("call");
    let f_callee = builder.str("function");
    let f_args = builder.str("arguments");
    let zero = builder.u32(0);
    let one = builder.u32(1);
    let two = builder.u32(2);

    for (idx, call) in calls.iter().enumerate() {
        let cid = builder.u32(*next_id);
        *next_id += 1;
        let line = builder.u32(call.line);
        rows.nodes
            .extend_from_slice(&[cid, call_kind, line, line, two]);
        let idx_num = builder.u32(u32::try_from(idx).unwrap_or(u32::MAX));
        rows.parents
            .extend_from_slice(&[cid, owner, f_call, idx_num]);

        let full = format!("{}({})", call.callee, call.args);
        if full.len() <= MAX_TEXT {
            let t = builder.str(&full);
            rows.texts.extend_from_slice(&[cid, t]);
        }

        let fn_id = builder.u32(*next_id);
        *next_id += 1;
        rows.nodes
            .extend_from_slice(&[fn_id, callee_kind, line, line, zero]);
        rows.parents
            .extend_from_slice(&[fn_id, cid, f_callee, zero]);
        let fn_t = builder.str(&call.callee);
        rows.texts.extend_from_slice(&[fn_id, fn_t]);

        let arg_id = builder.u32(*next_id);
        *next_id += 1;
        rows.nodes
            .extend_from_slice(&[arg_id, args_kind, line, line, zero]);
        rows.parents.extend_from_slice(&[arg_id, cid, f_args, one]);
        if call.args.len() <= MAX_TEXT {
            let arg_t = builder.str(&call.args);
            rows.texts.extend_from_slice(&[arg_id, arg_t]);
        }
    }
}
