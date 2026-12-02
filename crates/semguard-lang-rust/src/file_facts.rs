//! Per-file resolved context and combined cache digest for Rust files (RFD0024).
//!
//! Each file's combined digest hashes both its content and its resolved context (its
//! crates, symbol IDs, and `rust:test_only` flags), so unchanged files reuse cached
//! per-file rule answers while a change to a file's crate kind or enclosing
//! `#[cfg(test)]` invalidates only the affected files.

use std::sync::Arc;

use rustc_hash::FxHashSet;
use semguard_cache::Digest;
use semguard_graph::{Graph, SymbolIx};

use crate::raw_ast::RawAst;
use crate::summary::FileSummary;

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

/// A Rust file together with its resolved module instances and combined cache digest.
#[derive(Debug, Clone)]
pub struct FileContext {
    pub name: Arc<str>,
    pub summary: Arc<FileSummary>,
    pub digest: Digest,
    pub instances: Vec<FileInstance>,
    /// Ephemeral Step-1 AST snapshot for freshly parsed files; `None` on cache hits.
    pub raw_ast: Option<Arc<RawAst>>,
}

impl FileContext {
    /// Builds a file's context and computes its combined content + resolved-context digest.
    #[must_use]
    pub fn new(
        name: Arc<str>,
        summary: Arc<FileSummary>,
        content_digest: Digest,
        instances: Vec<FileInstance>,
        raw_ast: Option<Arc<RawAst>>,
        graph: &Graph,
    ) -> Self {
        let digest = context_digest(content_digest, &instances, graph);
        Self {
            name,
            summary,
            digest,
            instances,
            raw_ast,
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
            parts.push(b"-");
        }
        for slot in &instance.items {
            if let Some(symbol) = *slot {
                parts.push(graph.symbol(symbol).id.as_bytes());
                parts.push(if instance.test_only.contains(&symbol) {
                    b"1"
                } else {
                    b"0"
                });
            } else {
                parts.push(b"-");
            }
        }
    }
    Digest::of_parts(parts)
}
