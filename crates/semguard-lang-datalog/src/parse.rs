//! Datalog parser and AST emitter supporting Datafox and Soufflé `.dl` files.

use std::ops::Range;
use std::sync::Arc;

use datafox::{FactId, NumberedFactsBuilder};
use rustc_hash::FxHashMap;
use semguard_graph::comments::{self, Lines};
use semguard_lang::NumberedFile;
use semguard_lang::ast::{MAX_TEXT, emit_header};
use semguard_lang::summary::{
    Comment, CommentKind, Decl, DeclKind, FileSummary, NameRef, NameUse, Unknown,
};

use crate::Datalog;

/// A parsed `.dl` file kept between Step 1 and Step 3.
#[derive(Debug)]
pub struct ParsedDatalog {
    text: Arc<str>,
    items: Vec<Item>,
    comments: Vec<Comment>,
}

#[derive(Debug, Clone, Copy)]
enum ItemKind {
    Decl,
    Directive,
    Rule,
    Fact,
    Query,
}

impl ItemKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Decl => "decl",
            Self::Directive => "directive",
            Self::Rule => "rule",
            Self::Fact => "fact",
            Self::Query => "query",
        }
    }
}

#[derive(Debug)]
struct Item {
    kind: ItemKind,
    head: Option<String>,
    body_atoms: Vec<AtomRef>,
    line: u32,
    end_line: u32,
    raw: String,
}

struct Statement {
    start: u32,
    end: u32,
    text: String,
}

#[derive(Debug)]
struct AtomRef {
    name: String,
    negated: bool,
    line: u32,
}

impl ParsedDatalog {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let parsed_comments = scan_comments(text);
        let mut items = Vec::new();
        for stmt in split_statements(text) {
            if let Some(item) = classify_statement(&stmt.text, stmt.start, stmt.end) {
                items.push(item);
            }
        }
        Self {
            text: Arc::from(text),
            items,
            comments: parsed_comments,
        }
    }

    #[must_use]
    pub fn emit_numbered(&self, path: &str, summary: &FileSummary) -> Option<NumberedFile> {
        Some(numbered(path, summary, self))
    }
}

fn scan_comments(text: &str) -> Vec<Comment> {
    let lines = Lines::of(text);
    let mut spans: Vec<Range<usize>> = Vec::new();
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let stripped = raw.trim_end_matches(['\r', '\n']);
        let lead = stripped.len() - stripped.trim_start().len();
        let rest = &stripped[lead..];
        if rest.starts_with('%') || rest.starts_with("//") {
            spans.push((offset + lead)..(offset + stripped.len()));
        }
        offset += raw.len();
    }
    spans
        .iter()
        .enumerate()
        .map(|(at, span)| {
            let written = &text[span.clone()];
            let body = written
                .strip_prefix('%')
                .or_else(|| written.strip_prefix("//"))
                .unwrap_or(written)
                .trim()
                .to_owned();
            Comment {
                kind: CommentKind::Line,
                text: body,
                line: lines.line_of(span.start),
                placement: comments::placement(text, &spans, at),
            }
        })
        .collect()
}

fn strip_line_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut prev_esc = false;
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'"' && !prev_esc {
                in_str = false;
            }
            prev_esc = b == b'\\' && !prev_esc;
            continue;
        }
        if b == b'"' {
            in_str = true;
            prev_esc = false;
        } else if b == b'%' || (b == b'/' && bytes.get(i + 1) == Some(&b'/')) {
            return &line[..i];
        }
    }
    line
}

fn split_statements(text: &str) -> Vec<Statement> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut start = 0u32;
    let mut end = 0u32;
    for (idx, raw) in text.lines().enumerate() {
        let line_no = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let code = strip_line_comment(raw).trim();
        if code.is_empty() {
            continue;
        }
        if buf.is_empty() {
            start = line_no;
        } else {
            buf.push(' ');
        }
        buf.push_str(code);
        end = line_no;
        if code.ends_with('.') || (code.starts_with('.') && !code.contains(":-")) {
            out.push(Statement {
                start,
                end,
                text: std::mem::take(&mut buf),
            });
        }
    }
    if !buf.trim().is_empty() {
        out.push(Statement {
            start,
            end,
            text: buf,
        });
    }
    out
}

fn classify_statement(stmt: &str, line: u32, end_line: u32) -> Option<Item> {
    let trimmed = stmt.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix(".decl") {
        return Some(Item {
            kind: ItemKind::Decl,
            head: first_predicate(rest.trim()),
            body_atoms: Vec::new(),
            line,
            end_line,
            raw: trimmed.to_owned(),
        });
    }
    if trimmed.starts_with('.') {
        return Some(Item {
            kind: ItemKind::Directive,
            head: first_predicate(trimmed),
            body_atoms: Vec::new(),
            line,
            end_line,
            raw: trimmed.to_owned(),
        });
    }
    if let Some((lhs, rhs)) = trimmed.split_once(":-") {
        return Some(Item {
            kind: ItemKind::Rule,
            head: first_predicate(lhs.trim()),
            body_atoms: extract_atoms(rhs, line),
            line,
            end_line,
            raw: trimmed.to_owned(),
        });
    }
    let kind = if trimmed.ends_with('.') {
        ItemKind::Fact
    } else {
        ItemKind::Query
    };
    let head = if matches!(kind, ItemKind::Fact) {
        first_predicate(trimmed)
    } else {
        None
    };
    let body_atoms = if matches!(kind, ItemKind::Query) {
        extract_atoms(trimmed, line)
    } else {
        Vec::new()
    };
    Some(Item {
        kind,
        head,
        body_atoms,
        line,
        end_line,
        raw: trimmed.to_owned(),
    })
}

fn first_predicate(text: &str) -> Option<String> {
    let s = text.trim().trim_start_matches(['.', '!', ' ']);
    let end = s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != ':')?;
    if end == 0 {
        return None;
    }
    Some(s[..end].to_owned())
}

fn extract_atoms(body: &str, line: u32) -> Vec<AtomRef> {
    let mut out = Vec::new();
    let bytes = body.as_bytes();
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
        let negated = bytes[i] == b'!';
        let start = if negated { i + 1 } else { i };
        if start < bytes.len() && (bytes[start].is_ascii_lowercase() || bytes[start] == b'_') {
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b':')
            {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'(' {
                out.push(AtomRef {
                    name: body[start..end].to_owned(),
                    negated,
                    line,
                });
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn summarize(parsed: &ParsedDatalog) -> FileSummary {
    let mut summary = FileSummary {
        comments: parsed.comments.clone(),
        ..FileSummary::default()
    };
    let mut seen: FxHashMap<String, u32> = FxHashMap::default();
    for item in &parsed.items {
        let scope = item.head.as_ref().map(|head| {
            *seen.entry(head.clone()).or_insert_with(|| {
                let id = u32::try_from(summary.decls.len()).unwrap_or(u32::MAX);
                let span_lines = item.end_line.saturating_sub(item.line).saturating_add(1);
                summary.decls.push(Decl {
                    kind: DeclKind::Function,
                    name: head.clone(),
                    parent: None,
                    namespace: None,
                    line: item.line,
                    lines: span_lines,
                    bytes: (item.line, item.end_line),
                    modifiers: Vec::new(),
                    params: Vec::new(),
                    returns: None,
                });
                id
            })
        });
        for atom in &item.body_atoms {
            summary.refs.push(NameRef {
                scope,
                path: vec![atom.name.clone()],
                kind: NameUse::Call,
                unknown: Unknown::Outside,
                line: atom.line,
            });
        }
    }
    summary
}

pub fn numbered(path: &str, summary: &FileSummary, parsed: &ParsedDatalog) -> NumberedFile {
    let mut builder = NumberedFactsBuilder::new();
    let header = emit_header::<Datalog>(&mut builder, path, summary);
    let mut nodes = Vec::new();
    let mut parents = Vec::new();
    let mut texts = Vec::new();
    let mut decl_nodes = Vec::new();
    let mut next_id = 1u32;

    let root = builder.u32(next_id);
    next_id += 1;
    let root_kind = builder.str("program");
    let one = builder.u32(1);
    let total_lines =
        builder.u32(u32::try_from(parsed.text.lines().count().max(1)).unwrap_or(u32::MAX));
    let item_count = builder.u32(u32::try_from(parsed.items.len()).unwrap_or(u32::MAX));
    nodes.extend_from_slice(&[root, root_kind, one, total_lines, item_count]);
    decl_nodes.extend_from_slice(&[header.file_num, root]);

    let mut decl_by_name: FxHashMap<&str, FactId> = FxHashMap::default();
    for (decl, &sym) in summary.decls.iter().zip(&header.decl_nums) {
        decl_by_name.insert(&decl.name, sym);
    }

    for (idx, item) in parsed.items.iter().enumerate() {
        let id = builder.u32(next_id);
        next_id += 1;
        let kind = builder.str(item.kind.as_str());
        let line = builder.u32(item.line);
        let end_line = builder.u32(item.end_line);
        let child_n = builder.u32(u32::try_from(item.body_atoms.len()).unwrap_or(u32::MAX));
        nodes.extend_from_slice(&[id, kind, line, end_line, child_n]);
        let f_item = builder.str("item");
        let idx_num = builder.u32(u32::try_from(idx).unwrap_or(u32::MAX));
        parents.extend_from_slice(&[id, root, f_item, idx_num]);
        if item.raw.len() <= MAX_TEXT {
            let t = builder.str(&item.raw);
            texts.extend_from_slice(&[id, t]);
        }
        if let Some(head) = &item.head
            && let Some(&sym) = decl_by_name.get(head.as_str())
        {
            decl_nodes.extend_from_slice(&[sym, id]);
        }
        for (a_idx, atom) in item.body_atoms.iter().enumerate() {
            let aid = builder.u32(next_id);
            next_id += 1;
            let akind = builder.str(if atom.negated { "negated_atom" } else { "atom" });
            let aline = builder.u32(atom.line);
            let zero = builder.u32(0);
            nodes.extend_from_slice(&[aid, akind, aline, aline, zero]);
            let f_atom = builder.str("atom");
            let a_num = builder.u32(u32::try_from(a_idx).unwrap_or(u32::MAX));
            parents.extend_from_slice(&[aid, id, f_atom, a_num]);
            let name_t = builder.str(&atom.name);
            texts.extend_from_slice(&[aid, name_t]);
        }
    }

    builder.extend_rows(header.rels.of("node"), 5, &nodes);
    builder.extend_rows(header.rels.of("parent"), 4, &parents);
    builder.extend_rows(header.rels.of("text"), 2, &texts);
    builder.extend_rows(header.rels.of("decl_node"), 2, &decl_nodes);

    (builder.finish(), header.definitions)
}
