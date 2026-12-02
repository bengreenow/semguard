//! Per-file syntax facts for Rust: comments, constructs (`rust:syntax`,
//! `rust:syntax_part`, `rust:syntax_in`), and the file's slice of resolved symbols and
//! crate metadata (RFD0024).
//!
//! Each file's combined digest hashes both its content and its resolved context (its
//! crates, symbol IDs, and `rust:test_only` flags), so unchanged files reuse cached
//! per-file rule answers while a change to a file's crate kind or enclosing
//! `#[cfg(test)]` invalidates only the affected files.

use std::sync::Arc;

use anvil_cache::Digest;
use anvil_graph::{Atoms, FactSet, FactValue, Graph, SymbolIx};
use rustc_hash::FxHashSet;

use crate::comments;
use crate::summary::{FileSummary, Scope};

/// One resolved instance of a Rust file inside a crate's module tree.
#[derive(Debug, Clone)]
pub struct FileInstance {
    /// The crate symbol in the project graph.
    pub krate: SymbolIx,
    /// The Cargo package name.
    pub crate_package: Arc<str>,
    /// The Cargo target kind (`lib`, `bin`, `test`, `bench`, `example`).
    pub crate_target: &'static str,
    /// The module symbol this file defines, if any.
    pub module: Option<SymbolIx>,
    /// Each item in the file's summary mapped to its symbol in the project graph.
    pub items: Vec<Option<SymbolIx>>,
    /// Which of this instance's symbols are `rust:test_only`.
    pub test_only: FxHashSet<SymbolIx>,
}

impl FileInstance {
    fn scope_symbol(&self, scope: Scope) -> Option<SymbolIx> {
        match scope {
            Scope::File => self.module,
            Scope::Item(ix) => self.items.get(ix as usize).copied().flatten(),
        }
    }
}

/// A Rust file together with its resolved module instances and combined cache digest.
#[derive(Debug, Clone)]
pub struct FileContext {
    pub name: Arc<str>,
    pub summary: Arc<FileSummary>,
    pub digest: Digest,
    pub instances: Vec<FileInstance>,
}

impl FileContext {
    /// Builds a file's context and computes its combined content + resolved-context digest.
    #[must_use]
    pub fn new(
        name: Arc<str>,
        summary: Arc<FileSummary>,
        content_digest: Digest,
        instances: Vec<FileInstance>,
        graph: &Graph,
    ) -> Self {
        let digest = context_digest(content_digest, &instances, graph);
        Self {
            name,
            summary,
            digest,
            instances,
        }
    }

    /// Borrows this file with `graph` so its facts can be materialized on a cache miss.
    #[must_use]
    pub const fn as_source<'a>(&'a self, graph: &'a Graph) -> FileSource<'a> {
        FileSource {
            context: self,
            graph,
        }
    }
}

/// A Rust file ready for per-file rule evaluation: borrows the resolved graph so facts
/// are materialized only when the per-file answer cache misses.
#[derive(Debug, Clone, Copy)]
pub struct FileSource<'a> {
    context: &'a FileContext,
    graph: &'a Graph,
}

impl<'a> FileSource<'a> {
    #[must_use]
    pub fn name(&self) -> &'a str {
        &self.context.name
    }

    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.context.digest
    }

    /// Every syntax fact of this file (comments and constructs) together with the file's
    /// slice of resolved symbols, ancestry, crate metadata, and `rust:test_only`.
    #[must_use]
    pub fn facts(&self) -> FactSet {
        let facts = comments::facts(&self.context.name, &self.context.summary.comments);
        let file = &self.context.name;
        let ids: Vec<FactValue> = (0..self.context.summary.syntax.len())
            .map(|n| FactValue::Str(format!("{file}~s{n}").into()))
            .collect();
        let mut emitter = FileEmitter {
            context: self.context,
            graph: self.graph,
            ids: &ids,
            atoms: Atoms::default(),
            crates: FxHashSet::default(),
            symbols: FxHashSet::default(),
            test_only: FxHashSet::default(),
            facts,
        };
        for instance in &self.context.instances {
            emitter.emit_instance(instance);
        }
        emitter.facts
    }
}

struct FileEmitter<'a> {
    context: &'a FileContext,
    graph: &'a Graph,
    ids: &'a [FactValue],
    atoms: Atoms<'a>,
    crates: FxHashSet<SymbolIx>,
    symbols: FxHashSet<SymbolIx>,
    test_only: FxHashSet<SymbolIx>,
    facts: FactSet,
}

impl FileEmitter<'_> {
    fn emit_instance(&mut self, instance: &FileInstance) {
        if self.crates.insert(instance.krate) {
            let krate_id: FactValue = Arc::clone(&self.graph.symbol(instance.krate).id).into();
            self.facts.insert(
                "rust:crate",
                vec![
                    krate_id,
                    Arc::clone(&instance.crate_package).into(),
                    instance.crate_target.into(),
                ],
            );
            self.emit_symbol(instance.krate);
        }
        if let Some(module) = instance.module {
            self.emit_symbol_with_test(module, instance);
        }
        for symbol in instance.items.iter().flatten().copied() {
            self.emit_symbol_with_test(symbol, instance);
        }
        self.emit_constructs(instance);
    }

    fn emit_symbol_with_test(&mut self, symbol: SymbolIx, instance: &FileInstance) {
        self.emit_symbol(symbol);
        if instance.test_only.contains(&symbol) && self.test_only.insert(symbol) {
            self.facts.insert(
                "rust:test_only",
                vec![Arc::clone(&self.graph.symbol(symbol).id).into()],
            );
        }
    }

    fn emit_constructs(&mut self, instance: &FileInstance) {
        let file = &self.context.name;
        for (site, id) in self.context.summary.syntax.iter().zip(self.ids) {
            let Some(symbol) = instance.scope_symbol(site.scope) else {
                continue;
            };
            let scope: FactValue = Arc::clone(&self.graph.symbol(symbol).id).into();
            self.facts.insert(
                "rust:syntax",
                vec![
                    id.clone(),
                    scope,
                    self.atoms.get(site.kind.as_str()),
                    Arc::clone(file).into(),
                    site.line.into(),
                ],
            );
            for part in &site.parts {
                self.facts.insert(
                    "rust:syntax_part",
                    vec![
                        id.clone(),
                        self.atoms.get(&part.role),
                        self.atoms.get(&part.node),
                        self.atoms.get(&part.text),
                        part.children.into(),
                    ],
                );
            }
            if let Some(outer) = site.outer {
                self.facts.insert(
                    "rust:syntax_in",
                    vec![id.clone(), self.ids[outer as usize].clone()],
                );
            }
        }
    }

    fn emit_symbol(&mut self, ix: SymbolIx) {
        if !self.symbols.insert(ix) {
            return;
        }
        let sym = self.graph.symbol(ix);
        let id: FactValue = Arc::clone(&sym.id).into();
        self.facts.insert(
            "symbol",
            vec![
                id.clone(),
                sym.kind.as_str().into(),
                sym.name.as_str().into(),
            ],
        );
        if let Some(location) = &sym.location {
            self.facts.insert(
                "defined_at",
                vec![
                    id.clone(),
                    Arc::clone(&location.file).into(),
                    location.line.into(),
                ],
            );
        }
        if let Some(parent) = sym.parent {
            self.facts.insert(
                "parent",
                vec![id.clone(), Arc::clone(&self.graph.symbol(parent).id).into()],
            );
        }
        let mut current = Some(ix);
        while let Some(ancestor) = current {
            self.facts.insert(
                "within",
                vec![
                    id.clone(),
                    Arc::clone(&self.graph.symbol(ancestor).id).into(),
                ],
            );
            current = self.graph.symbol(ancestor).parent;
        }
    }
}

/// Hashes a file's content digest together with every resolved detail of its instances
/// that per-file facts expose (crates, symbol IDs, and `rust:test_only` bits).
fn context_digest(content_digest: Digest, instances: &[FileInstance], graph: &Graph) -> Digest {
    let mut parts: Vec<&[u8]> = Vec::with_capacity(1 + instances.len() * 8);
    parts.push(content_digest.as_ref());
    for instance in instances {
        parts.push(graph.symbol(instance.krate).id.as_bytes());
        parts.push(instance.crate_package.as_bytes());
        parts.push(instance.crate_target.as_bytes());
        if let Some(module) = instance.module {
            parts.push(graph.symbol(module).id.as_bytes());
            parts.push(if instance.test_only.contains(&module) {
                b"1"
            } else {
                b"0"
            });
        } else {
            parts.push(b"");
        }
        for &item in &instance.items {
            if let Some(sym) = item {
                parts.push(graph.symbol(sym).id.as_bytes());
                parts.push(if instance.test_only.contains(&sym) {
                    b"1"
                } else {
                    b"0"
                });
            } else {
                parts.push(b"");
            }
        }
    }
    Digest::of_parts(parts)
}
