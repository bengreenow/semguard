//! Shared parser infrastructure for pure-Rust native frontends (Carbon, Crystal, Pony,
//! Verse, WebAssembly): [`Native<L>`] implements [`Frontend`] once for any [`NativeLang`],
//! and shared comment scanning, AST building, summary extraction, and numbered-fact
//! emission eliminate duplication across native language crates.

use std::marker::PhantomData;
use std::ops::Range;

use datafox::{FactId, NumberedFactsBuilder};
use rustc_hash::FxHashMap;
use semguard_graph::Relation;
use semguard_graph::comments::{self, Lines};

use crate::ast::{MAX_TEXT, emit_header};
use crate::frontend::{Frontend, NumberedFile, Summarized};
use crate::summary::{
    Comment, CommentKind, Decl, DeclKind, FileSummary, Import, NameRef, NameUse, Unknown,
};
use crate::unit::Place;
use crate::units::{UnitScopes, Units};

/// A language whose files are parsed by a pure-Rust native parser rather than tree-sitter.
pub trait NativeLang: Units + Send + Sync + 'static {
    const NAME: &'static str;
    const PREFIX: &'static str;
    const EXTENSIONS: &'static [&'static str];
    const SKIPPED: &'static [&'static str];
    const SYNTAX: &'static [Relation];
    const VERSION: u32;

    /// Parses source text into a [`ParsedFile`].
    fn parse(text: &str) -> ParsedFile;

    /// The unit of the file at `path`.
    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        Place::directory(path, root_name)
    }
}

/// A [`NativeLang`], wrapped as a [`Frontend`].
#[derive(Debug)]
pub struct Native<L>(PhantomData<L>);

impl<L: NativeLang> Frontend for Native<L> {
    const NAME: &'static str = L::NAME;
    const PREFIX: &'static str = L::PREFIX;
    const EXTENSIONS: &'static [&'static str] = L::EXTENSIONS;
    const SKIPPED: &'static [&'static str] = L::SKIPPED;
    const SYNTAX: &'static [Relation] = L::SYNTAX;
    const VERSION: u32 = L::VERSION;
    const USES_AST: bool = true;

    type Scopes = UnitScopes<L>;
    type Parsed = ParsedFile;

    fn summarize(text: &str) -> FileSummary {
        summarize(&L::parse(text))
    }

    fn summarize_with_parsed(text: &str) -> Summarized<ParsedFile> {
        let parsed = L::parse(text);
        let summary = summarize(&parsed);
        Summarized {
            summary,
            parsed: Some(parsed),
        }
    }

    fn parse_file(text: &str) -> Option<ParsedFile> {
        Some(L::parse(text))
    }

    fn numbered_facts(
        path: &str,
        summary: &FileSummary,
        parsed: &ParsedFile,
    ) -> Option<NumberedFile> {
        Some(numbered::<Self>(path, summary, parsed))
    }

    fn unit(path: &str, markers: &[String], root_name: &str) -> Place {
        L::unit(path, markers, root_name)
    }
}

/// A parsed native-language file kept between Step 1 and Step 3.
#[derive(Debug)]
pub struct ParsedFile {
    pub total_lines: u32,
    pub nodes: Vec<AstNode>,
    pub comments: Vec<Comment>,
    pub imports: Vec<ParsedImport>,
}

/// One node in a native-language AST.
#[derive(Debug)]
pub struct AstNode {
    pub id: u32,
    pub parent: u32,
    pub kind_name: String,
    pub field: &'static str,
    pub name: Option<String>,
    pub decl_kind: Option<DeclKind>,
    pub line: u32,
    pub end_line: u32,
    pub text: String,
    pub calls: Vec<CallSite>,
}

/// Parameters to construct an [`AstNode`] via [`AstNode::new`].
#[derive(Debug)]
pub struct NodeInit<'a> {
    pub id: u32,
    pub parent: u32,
    pub kind_name: &'a str,
    pub field: &'static str,
    pub name: Option<String>,
    pub decl_kind: Option<DeclKind>,
    pub line: u32,
    pub text: &'a str,
}

impl AstNode {
    /// Creates an [`AstNode`] from [`NodeInit`].
    #[must_use]
    pub fn new(init: NodeInit<'_>) -> Self {
        Self {
            id: init.id,
            parent: init.parent,
            kind_name: init.kind_name.to_owned(),
            field: init.field,
            name: init.name,
            decl_kind: init.decl_kind,
            line: init.line,
            end_line: init.line,
            text: init.text.to_owned(),
            calls: Vec::new(),
        }
    }
}

/// Extends the `end_line` of the node with `id` in `nodes`.
pub fn close_node(nodes: &mut [AstNode], id: u32, end_line: u32) {
    if let Some(node) = nodes.iter_mut().rev().find(|n| n.id == id) {
        node.end_line = node.end_line.max(end_line);
    }
}

/// A call site attached to an [`AstNode`].
#[derive(Debug)]
pub struct CallSite {
    pub callee: String,
    pub args: Option<String>,
    pub line: u32,
}

/// A parsed import path and 1-based line.
#[derive(Debug)]
pub struct ParsedImport {
    pub path: Vec<String>,
    pub line: u32,
}

/// Configuration for [`scan_comments`].
#[derive(Debug, Clone, Copy)]
pub struct CommentSyntax {
    pub line: &'static [&'static str],
    pub block: Option<(&'static str, &'static str)>,
    pub nested_block: bool,
    pub single_quoted_strings: bool,
}

/// Result of [`scan_comments`]: structured comments plus comment-stripped text with
/// preserved line numbers.
#[derive(Debug)]
pub struct Scanned {
    pub comments: Vec<Comment>,
    pub stripped: String,
}

struct RawComment {
    span: Range<usize>,
    kind: CommentKind,
}

/// Scans comments according to `syntax`, skipping string literals, and returns both the
/// [`Comment`] list and a newline-preserving comment-stripped copy of `text`.
#[must_use]
pub fn scan_comments(text: &str, syntax: CommentSyntax) -> Scanned {
    let bytes = text.as_bytes();
    let mut raw = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' || (syntax.single_quoted_strings && bytes[i] == b'\'') {
            i = skip_string(bytes, i, bytes[i]);
            continue;
        }
        if let Some((open, close)) = syntax.block
            && bytes[i..].starts_with(open.as_bytes())
        {
            let start = i;
            i = skip_block(
                bytes,
                i,
                open.as_bytes(),
                close.as_bytes(),
                syntax.nested_block,
            );
            raw.push(RawComment {
                span: start..i,
                kind: CommentKind::Block,
            });
            continue;
        }
        if let Some(marker) = syntax
            .line
            .iter()
            .find(|m| bytes[i..].starts_with(m.as_bytes()))
        {
            let start = i;
            i += marker.len();
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
            raw.push(RawComment {
                span: start..i,
                kind: CommentKind::Line,
            });
            continue;
        }
        i += 1;
    }
    let spans: Vec<Range<usize>> = raw.iter().map(|c| c.span.clone()).collect();
    let lines = Lines::of(text);
    let comments = raw
        .iter()
        .enumerate()
        .map(|(at, item)| Comment {
            kind: item.kind,
            text: strip_markers(&text[item.span.clone()], item.kind, syntax),
            line: lines.line_of(item.span.start),
            placement: comments::placement(text, &spans, at),
        })
        .collect();
    let stripped = strip_spans(text, &spans);
    Scanned { comments, stripped }
}

fn strip_markers(written: &str, kind: CommentKind, syntax: CommentSyntax) -> String {
    match kind {
        CommentKind::Line => {
            let mut s = written;
            for marker in syntax.line {
                if let Some(rest) = s.strip_prefix(marker) {
                    s = rest;
                    break;
                }
            }
            let first = s.chars().next();
            if matches!(first, Some('/' | '#' | ';')) {
                s = s.trim_start_matches(['/', '#', ';']);
            }
            s.trim().to_owned()
        }
        CommentKind::Block | CommentKind::Doc => {
            if let Some((open, close)) = syntax.block {
                written
                    .strip_prefix(open)
                    .unwrap_or(written)
                    .strip_suffix(close)
                    .unwrap_or(written)
                    .trim()
                    .to_owned()
            } else {
                written.trim().to_owned()
            }
        }
    }
}

/// Advances past a quoted string literal starting at `start`.
#[must_use]
pub fn skip_string(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn skip_block(bytes: &[u8], start: usize, open: &[u8], close: &[u8], nested: bool) -> usize {
    let mut i = start + open.len();
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if nested && bytes[i..].starts_with(open) {
            depth += 1;
            i += open.len();
        } else if bytes[i..].starts_with(close) {
            depth -= 1;
            i += close.len();
        } else {
            i += 1;
        }
    }
    i
}

fn strip_spans(text: &str, spans: &[Range<usize>]) -> String {
    if spans.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for span in spans {
        out.push_str(&text[cursor..span.start]);
        for ch in text[span.clone()].chars() {
            out.push(if ch == '\n' { '\n' } else { ' ' });
        }
        cursor = span.end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Counts leading spaces (with tabs treated as 4 spaces).
#[must_use]
pub fn leading_spaces(raw: &str) -> usize {
    raw.bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .map(|b| if b == b'\t' { 4 } else { 1 })
        .sum()
}

/// Returns the leading ASCII identifier of `text`.
#[must_use]
pub fn leading_ident(text: &str) -> Option<&str> {
    leading_ident_with(text, &[])
}

/// Returns the leading ASCII identifier of `text`, permitting extra bytes in `extra`.
#[must_use]
pub fn leading_ident_with<'a>(text: &'a str, extra: &[u8]) -> Option<&'a str> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    if !first.is_ascii_alphabetic() && first != b'_' {
        return None;
    }
    let end = bytes
        .iter()
        .position(|b| !b.is_ascii_alphanumeric() && *b != b'_' && !extra.contains(b))
        .unwrap_or(bytes.len());
    Some(&text[..end])
}

/// Net `{` minus `}` count outside double-quoted strings.
#[must_use]
pub fn brace_delta(line: &str) -> i32 {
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

/// Whether `line` contains an empty `{}` block outside double-quoted strings.
#[must_use]
pub fn has_empty_braces(trimmed: &str) -> bool {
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

/// Extracts `ident(...)` (and optionally `ident[...]`) call sites on `line`, skipping
/// string literals and `skip_keywords`.
#[must_use]
pub fn extract_calls(
    text: &str,
    line: u32,
    allow_dots: bool,
    allow_brackets: bool,
    extra_ident: &[u8],
    skip_keywords: &[&str],
) -> Vec<CallSite> {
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
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || (allow_dots && bytes[i] == b'.')
                    || extra_ident.contains(&bytes[i]))
            {
                i += 1;
            }
            let ident = &text[start..i];
            let open = bytes.get(i).copied();
            let is_call = open == Some(b'(') || (allow_brackets && open == Some(b'['));
            if is_call && !skip_keywords.contains(&ident) {
                let args = open.map(|o| {
                    let c = if o == b'(' { b')' } else { b']' };
                    slice_delimited(&text[i..], o, c)
                });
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

fn slice_delimited(text: &str, open: u8, close: u8) -> String {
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

/// Builds a [`FileSummary`] from a [`ParsedFile`].
#[must_use]
pub fn summarize(parsed: &ParsedFile) -> FileSummary {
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
        let (Some(decl_kind), Some(name)) = (node.decl_kind, &node.name) else {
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
                path: call.callee.split('.').map(ToOwned::to_owned).collect(),
                kind: NameUse::Call,
                unknown: Unknown::Outside,
                line: call.line,
            });
        }
    }
    summary
}

#[derive(Default)]
struct FactRows {
    nodes: Vec<FactId>,
    parents: Vec<FactId>,
    texts: Vec<FactId>,
    decl_nodes: Vec<FactId>,
}

/// Emits numbered per-file AST facts for a [`ParsedFile`].
#[must_use]
pub fn numbered<F: Frontend>(
    path: &str,
    summary: &FileSummary,
    parsed: &ParsedFile,
) -> NumberedFile {
    let mut builder = NumberedFactsBuilder::new();
    let header = emit_header::<F>(&mut builder, path, summary);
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
        let kind = builder.str(&node.kind_name);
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

        if node.text.len() <= MAX_TEXT {
            let t = builder.str(&node.text);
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
        let arity = if call.args.is_some() { two } else { one };
        rows.nodes
            .extend_from_slice(&[cid, call_kind, line, line, arity]);
        let idx_num = builder.u32(u32::try_from(idx).unwrap_or(u32::MAX));
        rows.parents
            .extend_from_slice(&[cid, owner, f_call, idx_num]);

        let fn_id = builder.u32(*next_id);
        *next_id += 1;
        rows.nodes
            .extend_from_slice(&[fn_id, callee_kind, line, line, zero]);
        rows.parents
            .extend_from_slice(&[fn_id, cid, f_callee, zero]);
        let fn_t = builder.str(&call.callee);
        rows.texts.extend_from_slice(&[fn_id, fn_t]);

        if let Some(args) = &call.args {
            let arg_id = builder.u32(*next_id);
            *next_id += 1;
            rows.nodes
                .extend_from_slice(&[arg_id, args_kind, line, line, zero]);
            rows.parents.extend_from_slice(&[arg_id, cid, f_args, one]);
            if args.len() <= MAX_TEXT {
                let arg_t = builder.str(args);
                rows.texts.extend_from_slice(&[arg_id, arg_t]);
            }
        }
    }
}
