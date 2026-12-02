//! Rule-agnostic full `syn` AST small facts for Rust, emitted directly into
//! [`datafox::NumberedFacts`] (RFD0024).
//!
//! Emits per-file:
//! - Resolved context header (`rust:file`, `rust:crate`, `rust:test_only`, `symbol`,
//!   `parent`, `defined_at`, `within`)
//! - Comments (`rust:comment`, `rust:comment_span`, `rust:comment_fenced`,
//!   `rust:comment_word`, `rust:comment_code_word`, `rust:comment_beside`,
//!   `rust:comment_run`)
//! - Line metadata (`rust:line_tag` for `"blank"` and single-line `"attr"` lines)
//! - Full `syn` AST (`rust:node`, `rust:parent`, `rust:text`, `rust:decl_node`,
//!   `rust:node_open_comment`)

use std::path::Path;
use std::sync::Arc;

use datafox::{FactId, FactStore, InMemoryStorage, NumberedFacts, NumberedFactsBuilder, Value};
use rustc_hash::{FxHashMap, FxHashSet};
use semguard_cache::{Digest, Inputs};
use semguard_graph::comments::Lines;
use semguard_graph::{FactSet, FactValue, Graph, SymbolIx};

use crate::comments;
use crate::file_facts::{FileContext, FileInstance};
use crate::raw_ast::{self, RawAst};

/// Pre-numbered per-file facts together with `(symbol_id, line)` definitions.
pub type NumberedFile = (NumberedFacts, Vec<(Arc<str>, u32)>);

/// A Rust file ready for per-file rule evaluation: borrows the resolved graph so facts
/// are materialized only when the per-file answer cache misses.
#[derive(Debug, Clone, Copy)]
pub struct FileSource<'a> {
    context: &'a FileContext,
    graph: &'a Graph,
}

impl<'a> FileSource<'a> {
    #[must_use]
    pub const fn new(context: &'a FileContext, graph: &'a Graph) -> Self {
        Self { context, graph }
    }

    #[must_use]
    pub fn name(&self) -> &'a str {
        &self.context.name
    }

    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.context.digest
    }

    /// Emits this file's full AST, comments, and resolved context straight into
    /// [`NumberedFacts`], reusing the Step-1 [`RawAst`] when the file was freshly parsed
    /// and falling back to reading via `inputs` only when cached context changed.
    #[must_use]
    pub fn numbered(&self, root: &Path, inputs: &Inputs) -> Option<NumberedFile> {
        if let Some(raw) = &self.context.raw_ast {
            return Some(numbered_from_raw(self.context, self.graph, raw));
        }
        let text = inputs.read_to_string(&root.join(self.name())).ok()?;
        Some(numbered(self.context, self.graph, &text))
    }

    /// Every syntax fact of this file (full AST, comments, and resolved context) decoded
    /// into a [`FactSet`] from `text`, for `semguard facts --file` and tests.
    #[must_use]
    pub fn facts_from_text(&self, text: &str) -> FactSet {
        let (store, _) = numbered(self.context, self.graph, text);
        to_fact_set(store)
    }
}

/// Converts a [`NumberedFacts`] store for Rust back into a [`FactSet`].
#[must_use]
pub fn to_fact_set(numbered: NumberedFacts) -> FactSet {
    let storage = InMemoryStorage::from_numbered(numbered);
    let mut facts = FactSet::new();
    for &name in crate::SYNTAX.iter().chain(crate::OF_A_FILE.iter()) {
        decode_relation(&storage, name, &mut facts);
    }
    facts
}

fn decode_relation(storage: &InMemoryStorage, name: &'static str, facts: &mut FactSet) {
    for arity in 1..=6 {
        let pattern = vec![None; arity];
        for row in storage.scan(name, &pattern) {
            facts.insert(name, decode_row(row));
        }
    }
}

fn decode_row(row: &[Value]) -> Vec<FactValue> {
    row.iter()
        .map(|val| match val {
            Value::String(s) => FactValue::Str(Arc::clone(s)),
            Value::Integer(n) => FactValue::Int(*n),
        })
        .collect()
}

/// Emits a Rust file's resolved header, comments, line tags, and full `syn` AST directly
/// into [`NumberedFacts`], returning the numbered store and `(symbol_id, line)` defs.
#[must_use]
pub fn numbered(
    context: &FileContext,
    graph: &Graph,
    text: &str,
) -> (NumberedFacts, Vec<(Arc<str>, u32)>) {
    if let Some(raw) = &context.raw_ast {
        return numbered_from_raw(context, graph, raw);
    }
    let raw = raw_ast::parse(text);
    numbered_from_raw(context, graph, &raw)
}

fn numbered_from_raw(
    context: &FileContext,
    graph: &Graph,
    raw: &RawAst,
) -> (NumberedFacts, Vec<(Arc<str>, u32)>) {
    let mut builder = NumberedFactsBuilder::new();
    let file_num = builder.str(&context.name);
    builder.push("rust:file", &[file_num]);

    let (definitions, mut item_by_byte, module_syms) = emit_context(&mut builder, context, graph);
    let comment_by_start = emit_comments(&mut builder, &context.name, &raw.text);
    emit_line_tags(&mut builder, &raw.text);

    let mut nodes = Vec::with_capacity(raw.nodes.len() * 5);
    for n in &raw.nodes {
        let id = builder.u32(n.id);
        let kind = builder.str(n.tag);
        let start = builder.u32(n.start_line);
        let end = builder.u32(n.end_line);
        let children = builder.u32(n.children);
        nodes.extend_from_slice(&[id, kind, start, end, children]);
    }
    let mut parents = Vec::with_capacity(raw.parents.len() * 4);
    for p in &raw.parents {
        let id = builder.u32(p.id);
        let parent = builder.u32(p.parent);
        let field = builder.str(p.field);
        let index = builder.u32(p.index);
        parents.extend_from_slice(&[id, parent, field, index]);
    }
    let mut texts = Vec::with_capacity(raw.texts.len() * 2);
    for t in &raw.texts {
        let id = builder.u32(t.id);
        let val = builder.str(&raw.text_buf[t.start as usize..t.end as usize]);
        texts.extend_from_slice(&[id, val]);
    }
    let mut decl_nodes = Vec::with_capacity((context.summary.items.len() + 2) * 2);
    if let Some(root_id) = raw.root_id {
        let root_num = builder.u32(root_id);
        for sym in module_syms {
            decl_nodes.extend_from_slice(&[sym, root_num]);
        }
    }
    for db in &raw.decl_bytes {
        if let Some(syms) = item_by_byte.remove(&db.byte_start) {
            let nid = builder.u32(db.node_id);
            for sym in syms {
                decl_nodes.extend_from_slice(&[sym, nid]);
            }
        }
    }
    let mut open_comments = Vec::new();
    for oc in &raw.open_comments {
        if let Some(&cid) = comment_by_start.get(&oc.first_byte) {
            let nid = builder.u32(oc.node_id);
            open_comments.extend_from_slice(&[nid, cid]);
        }
    }

    builder.extend_rows("rust:node", 5, &nodes);
    builder.extend_rows("rust:parent", 4, &parents);
    builder.extend_rows("rust:text", 2, &texts);
    builder.extend_rows("rust:decl_node", 2, &decl_nodes);
    builder.extend_rows("rust:node_open_comment", 2, &open_comments);

    (builder.finish(), definitions)
}

type ContextOut = (
    Vec<(Arc<str>, u32)>,
    FxHashMap<u32, Vec<FactId>>,
    Vec<FactId>,
);

struct ContextEmitter<'a> {
    builder: &'a mut NumberedFactsBuilder,
    graph: &'a Graph,
    seen: FxHashSet<SymbolIx>,
    test_only: FxHashSet<SymbolIx>,
    definitions: Vec<(Arc<str>, u32)>,
}

impl ContextEmitter<'_> {
    fn emit_with_test(&mut self, symbol: SymbolIx, instance: &FileInstance) -> FactId {
        let id = self.emit_symbol(symbol);
        if instance.test_only.contains(&symbol) && self.test_only.insert(symbol) {
            self.builder.push("rust:test_only", &[id]);
        }
        id
    }

    fn emit_symbol(&mut self, symbol: SymbolIx) -> FactId {
        let data = self.graph.symbol(symbol);
        let id = self.builder.str(&data.id);
        if !self.seen.insert(symbol) {
            return id;
        }
        let kind = self.builder.str(data.kind.as_str());
        let name = self.builder.str(&data.name);
        self.builder.push("symbol", &[id, kind, name]);
        if let Some(parent) = data.parent {
            let parent_id = self.emit_symbol(parent);
            self.builder.push("parent", &[id, parent_id]);
        }
        if let Some(location) = &data.location {
            let file_num = self.builder.str(&location.file);
            let line_num = self.builder.u32(location.line);
            self.builder.push("defined_at", &[id, file_num, line_num]);
            self.definitions.push((Arc::clone(&data.id), location.line));
        }
        let mut current = Some(symbol);
        while let Some(anc) = current {
            let anc_id = self.builder.str(&self.graph.symbol(anc).id);
            self.builder.push("within", &[id, anc_id]);
            current = self.graph.symbol(anc).parent;
        }
        id
    }
}

fn emit_context(
    builder: &mut NumberedFactsBuilder,
    context: &FileContext,
    graph: &Graph,
) -> ContextOut {
    let mut item_by_byte: FxHashMap<u32, Vec<FactId>> = FxHashMap::default();
    let mut module_syms = Vec::new();
    let mut crates = FxHashSet::default();
    let mut cx = ContextEmitter {
        builder,
        graph,
        seen: FxHashSet::default(),
        test_only: FxHashSet::default(),
        definitions: Vec::new(),
    };

    for instance in &context.instances {
        if crates.insert(instance.krate) {
            let krate_id = cx.builder.str(&graph.symbol(instance.krate).id);
            let pkg = cx.builder.str(&instance.crate_package);
            let target = cx.builder.str(instance.crate_target);
            cx.builder.push("rust:crate", &[krate_id, pkg, target]);
            cx.emit_symbol(instance.krate);
        }
        if let Some(module) = instance.module {
            module_syms.push(cx.emit_with_test(module, instance));
        }
        for (item, slot) in context.summary.items.iter().zip(&instance.items) {
            let Some(symbol) = *slot else { continue };
            let sym_num = cx.emit_with_test(symbol, instance);
            item_by_byte
                .entry(item.byte_start)
                .or_default()
                .push(sym_num);
        }
    }
    (cx.definitions, item_by_byte, module_syms)
}

struct CommentEmitter<'a> {
    builder: &'a mut NumberedFactsBuilder,
    text: &'a str,
    ranges: Vec<std::ops::Range<usize>>,
    ids: Vec<FactId>,
    before: FactId,
    after: FactId,
    in_fence: bool,
    prev_doc_line: Option<u32>,
}

impl CommentEmitter<'_> {
    fn update_fence(&mut self, raw: &str, cid: FactId, start_line: u32, end_line: u32) {
        let is_doc_line = raw.starts_with("///") || raw.starts_with("//!");
        if !is_doc_line {
            self.in_fence = false;
            self.prev_doc_line = None;
            return;
        }
        if self.prev_doc_line.is_some_and(|p| start_line > p + 1) {
            self.in_fence = false;
        }
        let stripped = raw
            .strip_prefix("///")
            .or_else(|| raw.strip_prefix("//!"))
            .unwrap_or("");
        if stripped.trim_start().starts_with("```") {
            self.in_fence = !self.in_fence;
            self.builder.push("rust:comment_fenced", &[cid]);
        } else if self.in_fence {
            self.builder.push("rust:comment_fenced", &[cid]);
        }
        self.prev_doc_line = Some(end_line);
    }

    fn emit_details(&mut self, index: usize, body: &str) {
        let cid = self.ids[index];
        for word in semguard_graph::words(body) {
            let w = self.builder.str(&word);
            self.builder.push("rust:comment_word", &[cid, w]);
        }
        let placement = semguard_graph::comments::placement(self.text, &self.ranges, index);
        if placement.text_before {
            self.builder
                .push("rust:comment_beside", &[cid, self.before]);
        }
        if placement.text_after {
            self.builder.push("rust:comment_beside", &[cid, self.after]);
        }
        if placement.runs_on
            && let Some(&next_id) = self.ids.get(index + 1)
        {
            self.builder.push("rust:comment_run", &[cid, next_id]);
        }
        if let Some(code) = placement.code.as_deref() {
            for word in semguard_graph::code_words(code) {
                let w = self.builder.str(&word);
                self.builder.push("rust:comment_code_word", &[cid, w]);
            }
        }
    }
}

fn emit_comments(
    builder: &mut NumberedFactsBuilder,
    path: &str,
    text: &str,
) -> FxHashMap<usize, FactId> {
    let file_num = builder.str(path);
    let spans = comments::spans(text.as_bytes());
    let lines = Lines::of(text);
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let ranges: Vec<std::ops::Range<usize>> = spans.iter().map(|s| s.start..s.end).collect();
    let mut ids = Vec::with_capacity(spans.len());
    let mut by_start = FxHashMap::default();
    for (n, span) in spans.iter().enumerate() {
        let cid = builder.str(&format!("{path}~c{n}"));
        ids.push(cid);
        by_start.insert(span.start, cid);
    }

    let line_form = builder.str("line");
    let block_form = builder.str("block");
    let before = builder.str("before");
    let after = builder.str("after");
    let mut ce = CommentEmitter {
        builder,
        text,
        ranges,
        ids,
        before,
        after,
        in_fence: false,
        prev_doc_line: None,
    };

    for (n, span) in spans.iter().enumerate() {
        let cid = ce.ids[n];
        let raw = &text[span.start..span.end];
        let body = semguard_graph::comments::text(raw);
        let start_line = lines.line_of(span.start);
        let end_line = lines.line_of(span.end.saturating_sub(1).max(span.start));
        let col = u32::try_from(span.start - line_starts[start_line as usize - 1] + 1)
            .unwrap_or(u32::MAX);
        let form = if raw.starts_with("//") {
            line_form
        } else {
            block_form
        };
        let kind_num = ce.builder.str(span.kind().as_str());
        let text_num = ce.builder.str(&body);
        let start_num = ce.builder.u32(start_line);
        let col_num = ce.builder.u32(col);
        let end_num = ce.builder.u32(end_line);
        ce.builder.push(
            "rust:comment",
            &[cid, kind_num, text_num, file_num, start_num],
        );
        ce.builder.push(
            "rust:comment_span",
            &[cid, start_num, col_num, end_num, form],
        );
        ce.update_fence(raw, cid, start_line, end_line);
        ce.emit_details(n, &body);
    }
    by_start
}

fn emit_line_tags(builder: &mut NumberedFactsBuilder, text: &str) {
    let blank_tag = builder.str("blank");
    let attr_tag = builder.str("attr");
    for (ix, line_text) in text.lines().enumerate() {
        let ln = u32::try_from(ix + 1).unwrap_or(u32::MAX);
        let trimmed = line_text.trim();
        if trimmed.is_empty() {
            let lnum = builder.u32(ln);
            builder.push("rust:line_tag", &[lnum, blank_tag]);
        } else if (trimmed.starts_with("#[") || trimmed.starts_with("#!["))
            && trimmed.ends_with(']')
        {
            let lnum = builder.u32(ln);
            builder.push("rust:line_tag", &[lnum, attr_tag]);
        }
    }
}
