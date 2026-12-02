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

use anvil_cache::{Digest, Inputs};
use anvil_graph::comments::Lines;
use anvil_graph::{FactSet, FactValue, Graph, SymbolIx};
use datafox::{FactId, FactStore, InMemoryStorage, NumberedFacts, NumberedFactsBuilder, Value};
use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use rustc_hash::{FxHashMap, FxHashSet};
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;

use crate::comments;
use crate::file_facts::{FileContext, FileInstance};
use crate::syntax::{line, line_end};

/// Maximum byte length of atomic node text emitted into `rust:text`.
const MAX_TEXT: usize = 200;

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
    /// [`NumberedFacts`] by reading its text via `inputs`.
    #[must_use]
    pub fn numbered(&self, root: &Path, inputs: &Inputs) -> Option<NumberedFile> {
        let text = inputs.read_to_string(&root.join(self.name())).ok()?;
        Some(numbered(self.context, self.graph, &text))
    }

    /// Every syntax fact of this file (full AST, comments, and resolved context) decoded
    /// into a [`FactSet`] from `text`, for `anvil facts --file` and tests.
    #[must_use]
    pub fn facts_from_text(&self, text: &str) -> FactSet {
        let (store, _) = numbered(self.context, self.graph, text);
        to_fact_set(store)
    }

    /// Comment facts fallback when raw file text is not supplied.
    #[must_use]
    pub fn facts(&self) -> FactSet {
        comments::facts(&self.context.name, &self.context.summary.comments)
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
    let mut builder = NumberedFactsBuilder::new();
    let file_num = builder.str(&context.name);
    builder.push("rust:file", &[file_num]);

    let (definitions, item_by_byte, module_syms) = emit_context(&mut builder, context, graph);
    let comment_by_start = emit_comments(&mut builder, &context.name, text);
    emit_line_tags(&mut builder, text);

    let est = (text.len() / 16).max(16);
    let mut emitter = Emitter {
        builder: &mut builder,
        text,
        comment_by_start,
        item_by_byte,
        nodes: Vec::with_capacity(est * 5),
        parents: Vec::with_capacity(est * 4),
        texts: Vec::with_capacity(est * 2),
        decl_nodes: Vec::with_capacity((context.summary.items.len() + 2) * 2),
        open_comments: Vec::new(),
        next_id: 1,
    };

    if let Ok(parsed) = syn::parse_file(text) {
        let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
        let root_id = emitter.push_raw("File", 1, total_lines, parsed.items.len(), None);
        for sym in module_syms {
            emitter.decl_nodes.extend_from_slice(&[sym, root_id]);
        }
        emitter.emit_items(&parsed.items, root_id, "items");
    }

    let nodes = emitter.nodes;
    let parents = emitter.parents;
    let texts = emitter.texts;
    let decl_nodes = emitter.decl_nodes;
    let open_comments = emitter.open_comments;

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
        for word in anvil_graph::words(body) {
            let w = self.builder.str(&word);
            self.builder.push("rust:comment_word", &[cid, w]);
        }
        let placement = anvil_graph::comments::placement(self.text, &self.ranges, index);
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
            for word in anvil_graph::code_words(code) {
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
        let body = anvil_graph::comments::text(raw);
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

struct Emitter<'a> {
    builder: &'a mut NumberedFactsBuilder,
    text: &'a str,
    comment_by_start: FxHashMap<usize, FactId>,
    item_by_byte: FxHashMap<u32, Vec<FactId>>,
    nodes: Vec<FactId>,
    parents: Vec<FactId>,
    texts: Vec<FactId>,
    decl_nodes: Vec<FactId>,
    open_comments: Vec<FactId>,
    next_id: u32,
}

impl Emitter<'_> {
    fn push_raw(
        &mut self,
        kind: &str,
        start_line: u32,
        end_line: u32,
        children: usize,
        parent: Option<(FactId, &str, u32)>,
    ) -> FactId {
        let id = self.builder.u32(self.next_id);
        self.next_id += 1;
        let kind_num = self.builder.str(kind);
        let start_num = self.builder.u32(start_line);
        let end_num = self.builder.u32(end_line);
        let children_num = self
            .builder
            .u32(u32::try_from(children).unwrap_or(u32::MAX));
        self.nodes
            .extend_from_slice(&[id, kind_num, start_num, end_num, children_num]);
        if let Some((parent_id, field, index)) = parent {
            let field_num = self.builder.str(field);
            let ix_num = self.builder.u32(index);
            self.parents
                .extend_from_slice(&[id, parent_id, field_num, ix_num]);
        }
        id
    }

    fn link_decl(&mut self, id: FactId, span: Span) {
        let byte_start = u32::try_from(span.byte_range().start).unwrap_or(u32::MAX);
        if let Some(syms) = self.item_by_byte.remove(&byte_start) {
            for sym in syms {
                self.decl_nodes.extend_from_slice(&[sym, id]);
            }
        }
    }

    fn push_span(
        &mut self,
        kind: &str,
        start: Span,
        end: Span,
        children: usize,
        parent: Option<(FactId, &str, u32)>,
    ) -> FactId {
        let id = self.push_raw(kind, line(start), line_end(end), children, parent);
        self.link_decl(id, start);
        id
    }

    fn push_text(&mut self, id: FactId, value: &str) {
        if value.len() <= MAX_TEXT && !value.contains('\n') {
            let text_num = self.builder.str(value);
            self.texts.extend_from_slice(&[id, text_num]);
        }
    }

    fn check_open_comment(&mut self, id: FactId, open_brace: Span) {
        let opens = open_brace.byte_range().end;
        let Some(rest) = self.text.get(opens..) else {
            return;
        };
        let first = opens + (rest.len() - rest.trim_start().len());
        if let Some(&cid) = self.comment_by_start.get(&first) {
            self.open_comments.extend_from_slice(&[id, cid]);
        }
    }

    fn emit_attrs(&mut self, attrs: &[syn::Attribute], parent: FactId) {
        for (ix, attr) in attrs.iter().enumerate() {
            let ix = u32::try_from(ix).unwrap_or(u32::MAX);
            self.push_span(
                "Attribute",
                attr.pound_token.span,
                attr.bracket_token.span.close(),
                0,
                Some((parent, "attrs", ix)),
            );
        }
    }

    fn emit_items(&mut self, items: &[syn::Item], parent: FactId, field: &str) {
        for (ix, item) in items.iter().enumerate() {
            self.emit_item(item, parent, field, u32::try_from(ix).unwrap_or(u32::MAX));
        }
    }

    fn emit_item(&mut self, item: &syn::Item, parent: FactId, field: &str, ix: u32) {
        match item {
            syn::Item::Fn(f) => {
                let id = self.push_span(
                    "ItemFn",
                    f.sig.fn_token.span,
                    f.block.brace_token.span.close(),
                    f.block.stmts.len(),
                    Some((parent, field, ix)),
                );
                self.link_decl(id, f.sig.ident.span());
                self.emit_attrs(&f.attrs, id);
                self.emit_block(&f.block, id, "body", 0);
            }
            syn::Item::Impl(imp) => {
                let id = self.push_span(
                    "ItemImpl",
                    imp.impl_token.span,
                    imp.brace_token.span.close(),
                    imp.items.len(),
                    Some((parent, field, ix)),
                );
                self.emit_attrs(&imp.attrs, id);
                if let Some(tok) = imp.unsafety {
                    self.push_span("Token", tok.span, tok.span, 0, Some((id, "unsafe", 0)));
                }
                for (i, sub) in imp.items.iter().enumerate() {
                    self.emit_impl_item(sub, id, u32::try_from(i).unwrap_or(u32::MAX));
                }
            }
            syn::Item::Trait(tr) => {
                let id = self.push_span(
                    "ItemTrait",
                    tr.trait_token.span,
                    tr.brace_token.span.close(),
                    tr.items.len(),
                    Some((parent, field, ix)),
                );
                self.link_decl(id, tr.ident.span());
                self.emit_attrs(&tr.attrs, id);
                for (i, sub) in tr.items.iter().enumerate() {
                    self.emit_trait_item(sub, id, u32::try_from(i).unwrap_or(u32::MAX));
                }
            }
            syn::Item::Mod(_) | syn::Item::Const(_) | syn::Item::Static(_) | syn::Item::Use(_) => {
                self.emit_value_item(item, parent, field, ix);
            }
            syn::Item::Macro(m) => self.emit_item_macro(m, parent, field, ix),
            other => self.emit_other_item(other, parent, field, ix),
        }
    }

    fn emit_value_item(&mut self, item: &syn::Item, parent: FactId, field: &str, ix: u32) {
        match item {
            syn::Item::Mod(m) => {
                let end = match (&m.content, m.semi) {
                    (Some((brace, _)), _) => brace.span.close(),
                    (None, Some(semi)) => semi.spans[0],
                    (None, None) => m.ident.span(),
                };
                let count = m.content.as_ref().map_or(0, |(_, items)| items.len());
                let id = self.push_span(
                    "ItemMod",
                    m.mod_token.span,
                    end,
                    count,
                    Some((parent, field, ix)),
                );
                self.link_decl(id, m.ident.span());
                self.emit_attrs(&m.attrs, id);
                if let Some((_, items)) = &m.content {
                    self.emit_items(items, id, "items");
                }
            }
            syn::Item::Const(c) => {
                let id = self.push_span(
                    "ItemConst",
                    c.const_token.span,
                    c.semi_token.spans[0],
                    1,
                    Some((parent, field, ix)),
                );
                self.link_decl(id, c.ident.span());
                self.emit_attrs(&c.attrs, id);
                self.emit_expr(&c.expr, id, "expr", 0);
            }
            syn::Item::Static(s) => {
                let id = self.push_span(
                    "ItemStatic",
                    s.static_token.span,
                    s.semi_token.spans[0],
                    1,
                    Some((parent, field, ix)),
                );
                self.link_decl(id, s.ident.span());
                self.emit_attrs(&s.attrs, id);
                if let syn::StaticMutability::Mut(tok) = &s.mutability {
                    self.push_span("Token", tok.span, tok.span, 0, Some((id, "mut", 0)));
                }
                self.emit_expr(&s.expr, id, "expr", 0);
            }
            syn::Item::Use(u) => {
                let id = self.push_span(
                    "ItemUse",
                    u.use_token.span,
                    u.semi_token.spans[0],
                    1,
                    Some((parent, field, ix)),
                );
                self.emit_attrs(&u.attrs, id);
                self.emit_use_tree(&u.tree, id, "tree", 0);
            }
            _ => {}
        }
    }

    fn emit_item_macro(&mut self, m: &syn::ItemMacro, parent: FactId, field: &str, ix: u32) {
        let end = m
            .semi_token
            .map_or_else(|| m.mac.delimiter.span().close(), |s| s.spans[0]);
        if let Some(ident) = &m.ident {
            let id = self.push_span(
                "ItemMacro",
                m.mac.path.span(),
                end,
                0,
                Some((parent, field, ix)),
            );
            let name_byte = u32::try_from(ident.span().byte_range().start).unwrap_or(u32::MAX);
            if let Some(syms) = self.item_by_byte.remove(&name_byte) {
                for sym in syms {
                    self.decl_nodes.extend_from_slice(&[sym, id]);
                }
            }
            self.emit_attrs(&m.attrs, id);
            self.emit_macro_transcribers(m.mac.tokens.clone(), id);
        } else if let Some(items) = written_as::<syn::Item>(&m.mac) {
            let id = self.push_span(
                "MacroItems",
                m.mac.path.span(),
                end,
                items.len(),
                Some((parent, field, ix)),
            );
            self.emit_items(&items, id, "items");
        } else {
            self.emit_macro(&m.mac, parent, field, ix);
        }
    }

    fn emit_other_item(&mut self, item: &syn::Item, parent: FactId, field: &str, ix: u32) {
        let (kind, start, end) = match item {
            syn::Item::Struct(s) => {
                let end = match (&s.fields, s.semi_token) {
                    (syn::Fields::Named(f), _) => f.brace_token.span.close(),
                    (_, Some(semi)) => semi.spans[0],
                    _ => s.ident.span(),
                };
                ("ItemStruct", s.struct_token.span, end)
            }
            syn::Item::Enum(e) => ("ItemEnum", e.enum_token.span, e.brace_token.span.close()),
            syn::Item::Union(u) => (
                "ItemUnion",
                u.union_token.span,
                u.fields.brace_token.span.close(),
            ),
            syn::Item::Type(t) => ("ItemType", t.type_token.span, t.semi_token.spans[0]),
            syn::Item::ExternCrate(e) => (
                "ItemExternCrate",
                e.extern_token.span,
                e.semi_token.spans[0],
            ),
            syn::Item::ForeignMod(f) => (
                "ItemForeignMod",
                f.abi.extern_token.span,
                f.brace_token.span.close(),
            ),
            syn::Item::TraitAlias(t) => {
                ("ItemTraitAlias", t.trait_token.span, t.semi_token.spans[0])
            }
            _ => return,
        };
        let id = self.push_span(kind, start, end, 0, Some((parent, field, ix)));
        // Link named declarations whose `Item.byte_start` is their ident's start.
        if let Some(ident) = item_ident(item) {
            let b = u32::try_from(ident.span().byte_range().start).unwrap_or(u32::MAX);
            if let Some(syms) = self.item_by_byte.remove(&b) {
                for sym in syms {
                    self.decl_nodes.extend_from_slice(&[sym, id]);
                }
            }
        }
    }

    fn emit_impl_item(&mut self, item: &syn::ImplItem, parent: FactId, ix: u32) {
        match item {
            syn::ImplItem::Fn(f) => {
                let id = self.push_span(
                    "ImplItemFn",
                    f.sig.fn_token.span,
                    f.block.brace_token.span.close(),
                    f.block.stmts.len(),
                    Some((parent, "items", ix)),
                );
                let b = u32::try_from(f.sig.ident.span().byte_range().start).unwrap_or(u32::MAX);
                if let Some(syms) = self.item_by_byte.remove(&b) {
                    for sym in syms {
                        self.decl_nodes.extend_from_slice(&[sym, id]);
                    }
                }
                self.emit_attrs(&f.attrs, id);
                self.emit_block(&f.block, id, "body", 0);
            }
            syn::ImplItem::Const(c) => {
                let id = self.push_span(
                    "ImplItemConst",
                    c.const_token.span,
                    c.semi_token.spans[0],
                    1,
                    Some((parent, "items", ix)),
                );
                let b = u32::try_from(c.ident.span().byte_range().start).unwrap_or(u32::MAX);
                if let Some(syms) = self.item_by_byte.remove(&b) {
                    for sym in syms {
                        self.decl_nodes.extend_from_slice(&[sym, id]);
                    }
                }
                self.emit_attrs(&c.attrs, id);
                self.emit_expr(&c.expr, id, "expr", 0);
            }
            syn::ImplItem::Macro(m) => {
                if let Some(items) = written_as::<syn::ImplItem>(&m.mac) {
                    let id = self.push_span(
                        "MacroItems",
                        m.mac.path.span(),
                        m.mac.delimiter.span().close(),
                        items.len(),
                        Some((parent, "items", ix)),
                    );
                    for (i, sub) in items.iter().enumerate() {
                        self.emit_impl_item(sub, id, u32::try_from(i).unwrap_or(u32::MAX));
                    }
                } else {
                    self.emit_macro(&m.mac, parent, "items", ix);
                }
            }
            _ => {}
        }
    }

    fn emit_trait_item(&mut self, item: &syn::TraitItem, parent: FactId, ix: u32) {
        match item {
            syn::TraitItem::Fn(f) => {
                let end = f.default.as_ref().map_or_else(
                    || f.sig.paren_token.span.close(),
                    |b| b.brace_token.span.close(),
                );
                let id = self.push_span(
                    "TraitItemFn",
                    f.sig.fn_token.span,
                    end,
                    f.default.as_ref().map_or(0, |b| b.stmts.len()),
                    Some((parent, "items", ix)),
                );
                let b = u32::try_from(f.sig.ident.span().byte_range().start).unwrap_or(u32::MAX);
                if let Some(syms) = self.item_by_byte.remove(&b) {
                    for sym in syms {
                        self.decl_nodes.extend_from_slice(&[sym, id]);
                    }
                }
                self.emit_attrs(&f.attrs, id);
                if let Some(body) = &f.default {
                    self.emit_block(body, id, "body", 0);
                }
            }
            syn::TraitItem::Const(c) => {
                let id = self.push_span(
                    "TraitItemConst",
                    c.const_token.span,
                    c.semi_token.spans[0],
                    usize::from(c.default.is_some()),
                    Some((parent, "items", ix)),
                );
                self.link_decl(id, c.ident.span());
                self.emit_attrs(&c.attrs, id);
                if let Some((_, expr)) = &c.default {
                    self.emit_expr(expr, id, "expr", 0);
                }
            }
            syn::TraitItem::Macro(m) => {
                if let Some(items) = written_as::<syn::TraitItem>(&m.mac) {
                    let id = self.push_span(
                        "MacroItems",
                        m.mac.path.span(),
                        m.mac.delimiter.span().close(),
                        items.len(),
                        Some((parent, "items", ix)),
                    );
                    for (i, sub) in items.iter().enumerate() {
                        self.emit_trait_item(sub, id, u32::try_from(i).unwrap_or(u32::MAX));
                    }
                } else {
                    self.emit_macro(&m.mac, parent, "items", ix);
                }
            }
            _ => {}
        }
    }

    fn emit_block(&mut self, block: &syn::Block, parent: FactId, field: &str, ix: u32) -> FactId {
        let id = self.push_span(
            "Block",
            block.brace_token.span.open(),
            block.brace_token.span.close(),
            block.stmts.len(),
            Some((parent, field, ix)),
        );
        self.emit_stmts(&block.stmts, id);
        id
    }

    fn emit_stmts(&mut self, stmts: &[syn::Stmt], parent: FactId) {
        for (ix, stmt) in stmts.iter().enumerate() {
            let ix = u32::try_from(ix).unwrap_or(u32::MAX);
            match stmt {
                syn::Stmt::Local(local) => {
                    let id = self.push_span(
                        "Local",
                        local.let_token.span,
                        local.semi_token.spans[0],
                        0,
                        Some((parent, "stmts", ix)),
                    );
                    self.emit_attrs(&local.attrs, id);
                    self.emit_pat(&local.pat, id, "pat", 0);
                    if let Some(init) = &local.init {
                        self.emit_expr(&init.expr, id, "init", 0);
                        if let Some((_, diverge)) = &init.diverge {
                            self.emit_expr(diverge, id, "diverge", 0);
                        }
                    }
                }
                syn::Stmt::Item(item) => self.emit_item(item, parent, "stmts", ix),
                syn::Stmt::Expr(expr, _) => self.emit_expr(expr, parent, "stmts", ix),
                syn::Stmt::Macro(m) => self.emit_macro(&m.mac, parent, "stmts", ix),
            }
        }
    }

    fn emit_use_tree(&mut self, tree: &syn::UseTree, parent: FactId, field: &str, ix: u32) {
        match tree {
            syn::UseTree::Path(p) => {
                let id = self.push_span(
                    "UsePath",
                    p.ident.span(),
                    p.ident.span(),
                    1,
                    Some((parent, field, ix)),
                );
                self.push_text(id, &p.ident.to_string());
                self.emit_use_tree(&p.tree, id, "tree", 0);
            }
            syn::UseTree::Group(g) => {
                let id = self.push_span(
                    "UseGroup",
                    g.brace_token.span.open(),
                    g.brace_token.span.close(),
                    g.items.len(),
                    Some((parent, field, ix)),
                );
                for (i, sub) in g.items.iter().enumerate() {
                    self.emit_use_tree(sub, id, "items", u32::try_from(i).unwrap_or(u32::MAX));
                }
            }
            syn::UseTree::Glob(g) => {
                self.push_span(
                    "UseGlob",
                    g.star_token.span,
                    g.star_token.span,
                    0,
                    Some((parent, field, ix)),
                );
            }
            syn::UseTree::Name(n) => {
                let id = self.push_span(
                    "UseName",
                    n.ident.span(),
                    n.ident.span(),
                    0,
                    Some((parent, field, ix)),
                );
                self.push_text(id, &n.ident.to_string());
            }
            syn::UseTree::Rename(r) => {
                let id = self.push_span(
                    "UseRename",
                    r.ident.span(),
                    r.rename.span(),
                    0,
                    Some((parent, field, ix)),
                );
                self.push_text(id, &r.ident.to_string());
            }
        }
    }

    fn emit_expr(&mut self, expr: &syn::Expr, parent: FactId, field: &str, ix: u32) {
        match expr {
            syn::Expr::Unsafe(e) => {
                let id = self.push_span(
                    "ExprUnsafe",
                    e.unsafe_token.span,
                    e.block.brace_token.span.close(),
                    e.block.stmts.len(),
                    Some((parent, field, ix)),
                );
                self.check_open_comment(id, e.block.brace_token.span.open());
                self.emit_stmts(&e.block.stmts, id);
            }
            syn::Expr::Block(e) => {
                let id = self.push_span(
                    "ExprBlock",
                    e.block.brace_token.span.open(),
                    e.block.brace_token.span.close(),
                    e.block.stmts.len(),
                    Some((parent, field, ix)),
                );
                if let Some(label) = &e.label {
                    self.push_span(
                        "Label",
                        label.name.apostrophe,
                        label.name.ident.span(),
                        0,
                        Some((id, "label", 0)),
                    );
                }
                self.emit_stmts(&e.block.stmts, id);
            }
            syn::Expr::If(e) => {
                let id = self.push_span(
                    "ExprIf",
                    e.if_token.span,
                    e.then_branch.brace_token.span.close(),
                    0,
                    Some((parent, field, ix)),
                );
                self.emit_expr(&e.cond, id, "cond", 0);
                self.emit_block(&e.then_branch, id, "then", 0);
                if let Some((_, alt)) = &e.else_branch {
                    self.emit_expr(alt, id, "else", 0);
                }
            }
            syn::Expr::Match(e) => self.emit_match_expr(e, parent, field, ix),
            syn::Expr::Loop(_)
            | syn::Expr::While(_)
            | syn::Expr::ForLoop(_)
            | syn::Expr::Closure(_)
            | syn::Expr::Async(_)
            | syn::Expr::Const(_)
            | syn::Expr::TryBlock(_) => self.emit_control_expr(expr, parent, field, ix),
            syn::Expr::Macro(m) => self.emit_macro(&m.mac, parent, field, ix),
            other => self.emit_value_expr(other, parent, field, ix),
        }
    }

    fn emit_match_expr(&mut self, e: &syn::ExprMatch, parent: FactId, field: &str, ix: u32) {
        let id = self.push_span(
            "ExprMatch",
            e.match_token.span,
            e.brace_token.span.close(),
            e.arms.len(),
            Some((parent, field, ix)),
        );
        self.emit_expr(&e.expr, id, "expr", 0);
        for (i, arm) in e.arms.iter().enumerate() {
            let aid = self.push_span(
                "Arm",
                arm.pat.span(),
                arm.pat.span(),
                0,
                Some((id, "arm", u32::try_from(i).unwrap_or(u32::MAX))),
            );
            self.emit_pat(&arm.pat, aid, "pat", 0);
            if let Some((_, guard)) = &arm.guard {
                self.emit_expr(guard, aid, "guard", 0);
            }
            self.emit_expr(&arm.body, aid, "body", 0);
        }
    }

    fn emit_control_expr(&mut self, expr: &syn::Expr, parent: FactId, field: &str, ix: u32) {
        match expr {
            syn::Expr::Loop(e) => {
                let start = e
                    .label
                    .as_ref()
                    .map_or(e.loop_token.span, |l| l.name.apostrophe);
                self.emit_block_expr("ExprLoop", start, &e.body, (parent, field, ix));
            }
            syn::Expr::While(e) => {
                let start = e
                    .label
                    .as_ref()
                    .map_or(e.while_token.span, |l| l.name.apostrophe);
                let id = self.push_span(
                    "ExprWhile",
                    start,
                    e.body.brace_token.span.close(),
                    e.body.stmts.len(),
                    Some((parent, field, ix)),
                );
                self.emit_expr(&e.cond, id, "cond", 0);
                self.emit_stmts(&e.body.stmts, id);
            }
            syn::Expr::ForLoop(e) => {
                let start = e
                    .label
                    .as_ref()
                    .map_or(e.for_token.span, |l| l.name.apostrophe);
                let id = self.push_span(
                    "ExprForLoop",
                    start,
                    e.body.brace_token.span.close(),
                    e.body.stmts.len(),
                    Some((parent, field, ix)),
                );
                self.emit_pat(&e.pat, id, "pat", 0);
                self.emit_expr(&e.expr, id, "expr", 0);
                self.emit_stmts(&e.body.stmts, id);
            }
            syn::Expr::Closure(e) => {
                let id = self.push_span(
                    "ExprClosure",
                    e.or1_token.span,
                    e.or2_token.span,
                    e.inputs.len(),
                    Some((parent, field, ix)),
                );
                for (i, inp) in e.inputs.iter().enumerate() {
                    self.emit_pat(inp, id, "inputs", u32::try_from(i).unwrap_or(u32::MAX));
                }
                self.emit_expr(&e.body, id, "body", 0);
            }
            syn::Expr::Async(e) => {
                self.emit_block_expr(
                    "ExprAsync",
                    e.async_token.span,
                    &e.block,
                    (parent, field, ix),
                );
            }
            syn::Expr::Const(e) => {
                self.emit_block_expr(
                    "ExprConst",
                    e.const_token.span,
                    &e.block,
                    (parent, field, ix),
                );
            }
            syn::Expr::TryBlock(e) => {
                self.emit_block_expr(
                    "ExprTryBlock",
                    e.try_token.span,
                    &e.block,
                    (parent, field, ix),
                );
            }
            _ => {}
        }
    }

    fn emit_block_expr(
        &mut self,
        kind: &str,
        start: Span,
        block: &syn::Block,
        parent: (FactId, &str, u32),
    ) {
        let id = self.push_span(
            kind,
            start,
            block.brace_token.span.close(),
            block.stmts.len(),
            Some(parent),
        );
        self.emit_stmts(&block.stmts, id);
    }

    fn emit_value_expr(&mut self, expr: &syn::Expr, parent: FactId, field: &str, ix: u32) {
        let start = first_token(expr);
        match expr {
            syn::Expr::Struct(e) => {
                let id = self.push_span(
                    "ExprStruct",
                    e.brace_token.span.open(),
                    e.brace_token.span.close(),
                    e.fields.len(),
                    Some((parent, field, ix)),
                );
                for (i, f) in e.fields.iter().enumerate() {
                    let fid = self.push_span(
                        "FieldValue",
                        f.member.span(),
                        f.member.span(),
                        1,
                        Some((id, "fields", u32::try_from(i).unwrap_or(u32::MAX))),
                    );
                    self.emit_expr(&f.expr, fid, "expr", 0);
                }
                if let Some(rest) = &e.rest {
                    self.emit_expr(rest, id, "rest", 0);
                }
            }
            syn::Expr::Call(e) => {
                let id = self.push_span(
                    "ExprCall",
                    start,
                    e.paren_token.span.close(),
                    e.args.len(),
                    Some((parent, field, ix)),
                );
                self.emit_expr(&e.func, id, "func", 0);
                self.emit_exprs(e.args.iter(), id, "args");
            }
            syn::Expr::MethodCall(e) => {
                let id = self.push_span(
                    "ExprMethodCall",
                    start,
                    e.paren_token.span.close(),
                    e.args.len(),
                    Some((parent, field, ix)),
                );
                self.push_text(id, &e.method.to_string());
                self.emit_expr(&e.receiver, id, "receiver", 0);
                self.emit_exprs(e.args.iter(), id, "args");
            }
            syn::Expr::Assign(e) => {
                let id = self.push_span(
                    "ExprAssign",
                    start,
                    e.eq_token.spans[0],
                    2,
                    Some((parent, field, ix)),
                );
                self.push_span(
                    "Token",
                    e.eq_token.spans[0],
                    e.eq_token.spans[0],
                    0,
                    Some((id, "op", 0)),
                );
                self.emit_expr(&e.left, id, "left", 0);
                self.emit_expr(&e.right, id, "right", 0);
            }
            syn::Expr::Path(e) => {
                let id = self.push_span("ExprPath", start, start, 0, Some((parent, field, ix)));
                let path = path_text(&e.path);
                self.push_text(id, &path);
            }
            other => self.emit_simple_expr(other, start, parent, field, ix),
        }
    }

    fn emit_simple_expr(
        &mut self,
        expr: &syn::Expr,
        start: Span,
        parent: FactId,
        field: &str,
        ix: u32,
    ) {
        let id = self.push_span(
            expr_kind_name(expr),
            start,
            start,
            0,
            Some((parent, field, ix)),
        );
        match expr {
            syn::Expr::Paren(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::Group(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::Try(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::Await(e) => self.emit_expr(&e.base, id, "base", 0),
            syn::Expr::Binary(e) => {
                self.emit_expr(&e.left, id, "left", 0);
                self.emit_expr(&e.right, id, "right", 0);
            }
            syn::Expr::Unary(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::Reference(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::RawAddr(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::Cast(e) => self.emit_expr(&e.expr, id, "expr", 0),
            syn::Expr::Field(e) => self.emit_expr(&e.base, id, "base", 0),
            syn::Expr::Index(e) => {
                self.emit_expr(&e.expr, id, "expr", 0);
                self.emit_expr(&e.index, id, "index", 0);
            }
            syn::Expr::Array(e) => self.emit_exprs(e.elems.iter(), id, "elems"),
            syn::Expr::Repeat(e) => {
                self.emit_expr(&e.expr, id, "expr", 0);
                self.emit_expr(&e.len, id, "len", 0);
            }
            syn::Expr::Tuple(e) => self.emit_exprs(e.elems.iter(), id, "elems"),
            syn::Expr::Range(e) => {
                if let Some(s) = &e.start {
                    self.emit_expr(s, id, "start", 0);
                }
                if let Some(en) = &e.end {
                    self.emit_expr(en, id, "end", 0);
                }
            }
            syn::Expr::Return(e) => {
                if let Some(v) = &e.expr {
                    self.emit_expr(v, id, "expr", 0);
                }
            }
            syn::Expr::Break(e) => {
                if let Some(v) = &e.expr {
                    self.emit_expr(v, id, "expr", 0);
                }
            }
            syn::Expr::Yield(e) => {
                if let Some(v) = &e.expr {
                    self.emit_expr(v, id, "expr", 0);
                }
            }
            syn::Expr::Let(e) => {
                self.emit_pat(&e.pat, id, "pat", 0);
                self.emit_expr(&e.expr, id, "expr", 0);
            }
            _ => {}
        }
    }

    fn emit_exprs<'e>(
        &mut self,
        exprs: impl Iterator<Item = &'e syn::Expr>,
        parent: FactId,
        field: &str,
    ) {
        for (i, expr) in exprs.enumerate() {
            self.emit_expr(expr, parent, field, u32::try_from(i).unwrap_or(u32::MAX));
        }
    }

    fn emit_pat(&mut self, pat: &syn::Pat, parent: FactId, field: &str, ix: u32) {
        match pat {
            syn::Pat::Wild(p) => {
                self.push_span(
                    "PatWild",
                    p.underscore_token.span,
                    p.underscore_token.span,
                    0,
                    Some((parent, field, ix)),
                );
            }
            syn::Pat::Ident(p) => {
                let id = self.push_span(
                    "PatIdent",
                    p.ident.span(),
                    p.ident.span(),
                    usize::from(p.subpat.is_some()),
                    Some((parent, field, ix)),
                );
                self.push_text(id, &p.ident.to_string());
                if let Some(by_ref) = &p.by_ref {
                    self.push_span(
                        "Token",
                        by_ref.span,
                        by_ref.span,
                        0,
                        Some((id, "by_ref", 0)),
                    );
                }
                if let Some(mutability) = &p.mutability {
                    self.push_span(
                        "Token",
                        mutability.span,
                        mutability.span,
                        0,
                        Some((id, "mut", 0)),
                    );
                }
                if let Some((_, sub)) = &p.subpat {
                    self.emit_pat(sub, id, "subpat", 0);
                }
            }
            syn::Pat::Struct(_)
            | syn::Pat::Tuple(_)
            | syn::Pat::TupleStruct(_)
            | syn::Pat::Slice(_)
            | syn::Pat::Or(_) => self.emit_compound_pat(pat, parent, field, ix),
            other => self.emit_leaf_pat(other, parent, field, ix),
        }
    }

    fn emit_compound_pat(&mut self, pat: &syn::Pat, parent: FactId, field: &str, ix: u32) {
        match pat {
            syn::Pat::Struct(p) => {
                let id = self.push_span(
                    "PatStruct",
                    p.brace_token.span.open(),
                    p.brace_token.span.close(),
                    p.fields.len(),
                    Some((parent, field, ix)),
                );
                for (i, f) in p.fields.iter().enumerate() {
                    self.emit_pat(&f.pat, id, "fields", u32::try_from(i).unwrap_or(u32::MAX));
                }
                if let Some(rest) = &p.rest {
                    self.push_span(
                        "PatRest",
                        rest.dot2_token.spans[0],
                        rest.dot2_token.spans[1],
                        0,
                        Some((id, "rest", 0)),
                    );
                }
            }
            syn::Pat::Tuple(p) => {
                let id = self.push_span(
                    "PatTuple",
                    p.paren_token.span.open(),
                    p.paren_token.span.close(),
                    p.elems.len(),
                    Some((parent, field, ix)),
                );
                self.emit_pats(p.elems.iter(), id, "elems");
            }
            syn::Pat::TupleStruct(p) => {
                let id = self.push_span(
                    "PatTupleStruct",
                    p.paren_token.span.open(),
                    p.paren_token.span.close(),
                    p.elems.len(),
                    Some((parent, field, ix)),
                );
                self.emit_pats(p.elems.iter(), id, "elems");
            }
            syn::Pat::Slice(p) => {
                let id = self.push_span(
                    "PatSlice",
                    p.bracket_token.span.open(),
                    p.bracket_token.span.close(),
                    p.elems.len(),
                    Some((parent, field, ix)),
                );
                self.emit_pats(p.elems.iter(), id, "elems");
            }
            syn::Pat::Or(p) => {
                let span = p.cases.first().map_or_else(Span::call_site, Spanned::span);
                let id = self.push_span(
                    "PatOr",
                    span,
                    span,
                    p.cases.len(),
                    Some((parent, field, ix)),
                );
                self.emit_pats(p.cases.iter(), id, "cases");
            }
            _ => {}
        }
    }

    fn emit_leaf_pat(&mut self, pat: &syn::Pat, parent: FactId, field: &str, ix: u32) {
        match pat {
            syn::Pat::Reference(p) => {
                let id = self.push_span(
                    "PatReference",
                    p.and_token.span,
                    p.and_token.span,
                    1,
                    Some((parent, field, ix)),
                );
                self.emit_pat(&p.pat, id, "pat", 0);
            }
            syn::Pat::Paren(p) => {
                let id = self.push_span(
                    "PatParen",
                    p.paren_token.span.open(),
                    p.paren_token.span.close(),
                    1,
                    Some((parent, field, ix)),
                );
                self.emit_pat(&p.pat, id, "pat", 0);
            }
            syn::Pat::Lit(p) => {
                let span = p.lit.span();
                self.push_span("PatLit", span, span, 0, Some((parent, field, ix)));
            }
            syn::Pat::Range(p) => {
                let span = p.span();
                self.push_span("PatRange", span, span, 0, Some((parent, field, ix)));
            }
            syn::Pat::Type(p) => {
                let id = self.push_span(
                    "PatType",
                    p.colon_token.span,
                    p.colon_token.span,
                    1,
                    Some((parent, field, ix)),
                );
                self.emit_pat(&p.pat, id, "pat", 0);
            }
            syn::Pat::Path(p) => {
                let span = path_token(&p.path);
                let id = self.push_span("PatPath", span, span, 0, Some((parent, field, ix)));
                self.push_text(id, &path_text(&p.path));
            }
            syn::Pat::Rest(p) => {
                self.push_span(
                    "PatRest",
                    p.dot2_token.spans[0],
                    p.dot2_token.spans[1],
                    0,
                    Some((parent, field, ix)),
                );
            }
            syn::Pat::Const(p) => {
                let id = self.push_span(
                    "PatConst",
                    p.const_token.span,
                    p.block.brace_token.span.close(),
                    p.block.stmts.len(),
                    Some((parent, field, ix)),
                );
                self.emit_stmts(&p.block.stmts, id);
            }
            syn::Pat::Macro(p) => self.emit_macro(&p.mac, parent, field, ix),
            _ => {}
        }
    }

    fn emit_pats<'p>(
        &mut self,
        pats: impl Iterator<Item = &'p syn::Pat>,
        parent: FactId,
        field: &str,
    ) {
        for (i, pat) in pats.enumerate() {
            self.emit_pat(pat, parent, field, u32::try_from(i).unwrap_or(u32::MAX));
        }
    }

    fn emit_macro(&mut self, mac: &syn::Macro, parent: FactId, field: &str, ix: u32) {
        let id = self.push_span(
            "ExprMacro",
            mac.bang_token.span,
            mac.delimiter.span().close(),
            0,
            Some((parent, field, ix)),
        );
        let parsed =
            Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated.parse2(mac.tokens.clone());
        if let Ok(args) = parsed {
            self.emit_exprs(args.iter(), id, "args");
        } else {
            self.emit_token_stream(mac.tokens.clone(), id);
        }
    }

    fn emit_macro_transcribers(&mut self, tokens: TokenStream, parent: FactId) {
        let trees: Vec<TokenTree> = tokens.into_iter().collect();
        for (at, tree) in trees.iter().enumerate().skip(2) {
            let arrow = matches!(
                (&trees[at - 2], &trees[at - 1]),
                (TokenTree::Punct(eq), TokenTree::Punct(gt))
                    if eq.as_char() == '=' && gt.as_char() == '>'
            );
            if let (true, TokenTree::Group(transcriber)) = (arrow, tree) {
                self.emit_token_stream(transcriber.stream(), parent);
            }
        }
    }

    fn emit_token_stream(&mut self, tokens: TokenStream, parent: FactId) {
        let trees: Vec<TokenTree> = tokens.into_iter().collect();
        for (ix, tree) in trees.iter().enumerate() {
            let ix_u32 = u32::try_from(ix).unwrap_or(u32::MAX);
            match tree {
                TokenTree::Group(group) => {
                    let delim = match group.delimiter() {
                        Delimiter::Brace => "{",
                        Delimiter::Parenthesis => "(",
                        Delimiter::Bracket => "[",
                        Delimiter::None => "",
                    };
                    let id = self.push_span(
                        "TokenGroup",
                        group.span_open(),
                        group.span_close(),
                        0,
                        Some((parent, "tokens", ix_u32)),
                    );
                    if !delim.is_empty() {
                        self.push_text(id, delim);
                    }
                    if group.delimiter() == Delimiter::Brace {
                        self.check_open_comment(id, group.span_open());
                    }
                    self.emit_token_stream(group.stream(), id);
                }
                TokenTree::Ident(ident) => {
                    let s = ident.to_string();
                    let id = self.push_span(
                        "TokenIdent",
                        ident.span(),
                        ident.span(),
                        0,
                        Some((parent, "tokens", ix_u32)),
                    );
                    self.push_text(id, &s);
                }
                _ => {}
            }
        }
    }
}

fn written_as<T: syn::parse::Parse>(mac: &syn::Macro) -> Option<Vec<T>> {
    let parse = |input: syn::parse::ParseStream<'_>| {
        let mut items = Vec::new();
        while !input.is_empty() {
            items.push(input.parse::<T>()?);
        }
        Ok(items)
    };
    parse.parse2(mac.tokens.clone()).ok()
}

fn item_ident(item: &syn::Item) -> Option<&syn::Ident> {
    match item {
        syn::Item::Struct(s) => Some(&s.ident),
        syn::Item::Enum(e) => Some(&e.ident),
        syn::Item::Union(u) => Some(&u.ident),
        syn::Item::Type(t) => Some(&t.ident),
        syn::Item::TraitAlias(t) => Some(&t.ident),
        _ => None,
    }
}

fn path_text(path: &syn::Path) -> String {
    let mut out = String::new();
    if path.leading_colon.is_some() {
        out.push_str("::");
    }
    for (i, seg) in path.segments.iter().enumerate() {
        if i > 0 {
            out.push_str("::");
        }
        out.push_str(&seg.ident.to_string());
    }
    out
}

fn expr_kind_name(expr: &syn::Expr) -> &'static str {
    match expr {
        syn::Expr::Paren(_) => "ExprParen",
        syn::Expr::Group(_) => "ExprGroup",
        syn::Expr::Try(_) => "ExprTry",
        syn::Expr::Await(_) => "ExprAwait",
        syn::Expr::Binary(_) => "ExprBinary",
        syn::Expr::Unary(_) => "ExprUnary",
        syn::Expr::Reference(_) => "ExprReference",
        syn::Expr::RawAddr(_) => "ExprRawAddr",
        syn::Expr::Cast(_) => "ExprCast",
        syn::Expr::Field(_) => "ExprField",
        syn::Expr::Index(_) => "ExprIndex",
        syn::Expr::Array(_) => "ExprArray",
        syn::Expr::Repeat(_) => "ExprRepeat",
        syn::Expr::Tuple(_) => "ExprTuple",
        syn::Expr::Range(_) => "ExprRange",
        syn::Expr::Return(_) => "ExprReturn",
        syn::Expr::Break(_) => "ExprBreak",
        syn::Expr::Continue(_) => "ExprContinue",
        syn::Expr::Yield(_) => "ExprYield",
        syn::Expr::Let(_) => "ExprLet",
        syn::Expr::Lit(_) => "ExprLit",
        syn::Expr::Infer(_) => "ExprInfer",
        _ => "ExprOther",
    }
}

fn first_token(expr: &syn::Expr) -> Span {
    match expr {
        syn::Expr::Assign(e) => first_token(&e.left),
        syn::Expr::Await(e) => first_token(&e.base),
        syn::Expr::Binary(e) => first_token(&e.left),
        syn::Expr::Call(e) => first_token(&e.func),
        syn::Expr::Cast(e) => first_token(&e.expr),
        syn::Expr::Field(e) => first_token(&e.base),
        syn::Expr::Group(e) => first_token(&e.expr),
        syn::Expr::Index(e) => first_token(&e.expr),
        syn::Expr::MethodCall(e) => first_token(&e.receiver),
        syn::Expr::Try(e) => first_token(&e.expr),
        syn::Expr::Range(syn::ExprRange {
            start: Some(start), ..
        }) => first_token(start),
        syn::Expr::Array(e) => e.bracket_token.span.open(),
        syn::Expr::Repeat(e) => e.bracket_token.span.open(),
        syn::Expr::Paren(e) => e.paren_token.span.open(),
        syn::Expr::Tuple(e) => e.paren_token.span.open(),
        syn::Expr::Async(e) => e.async_token.span,
        syn::Expr::Break(e) => e.break_token.span,
        syn::Expr::Const(e) => e.const_token.span,
        syn::Expr::Continue(e) => e.continue_token.span,
        syn::Expr::If(e) => e.if_token.span,
        syn::Expr::Infer(e) => e.underscore_token.span,
        syn::Expr::Let(e) => e.let_token.span,
        syn::Expr::Lit(e) => e.lit.span(),
        syn::Expr::Match(e) => e.match_token.span,
        syn::Expr::RawAddr(e) => e.and_token.span,
        syn::Expr::Reference(e) => e.and_token.span,
        syn::Expr::Return(e) => e.return_token.span,
        syn::Expr::TryBlock(e) => e.try_token.span,
        syn::Expr::Unsafe(e) => e.unsafe_token.span,
        syn::Expr::Yield(e) => e.yield_token.span,
        syn::Expr::Macro(e) => path_token(&e.mac.path),
        syn::Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Deref(star),
            ..
        }) => star.spans[0],
        syn::Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Not(not),
            ..
        }) => not.spans[0],
        syn::Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(minus),
            ..
        }) => minus.spans[0],
        syn::Expr::Path(syn::ExprPath {
            qself: None, path, ..
        })
        | syn::Expr::Struct(syn::ExprStruct {
            qself: None, path, ..
        }) => path_token(path),
        syn::Expr::Block(syn::ExprBlock { label, block, .. }) => label
            .as_ref()
            .map_or_else(|| block.brace_token.span.open(), |l| l.name.apostrophe),
        syn::Expr::ForLoop(e) => e
            .label
            .as_ref()
            .map_or(e.for_token.span, |l| l.name.apostrophe),
        syn::Expr::Loop(e) => e
            .label
            .as_ref()
            .map_or(e.loop_token.span, |l| l.name.apostrophe),
        syn::Expr::While(e) => e
            .label
            .as_ref()
            .map_or(e.while_token.span, |l| l.name.apostrophe),
        other => other.span(),
    }
}

fn path_token(path: &syn::Path) -> Span {
    match (&path.leading_colon, path.segments.first()) {
        (Some(colon), _) => colon.spans[0],
        (None, Some(segment)) => segment.ident.span(),
        (None, None) => path.span(),
    }
}
