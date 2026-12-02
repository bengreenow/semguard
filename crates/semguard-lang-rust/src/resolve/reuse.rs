//! Resolving only what changed (RFD0007). Each instance's references are kept under a
//! key made of everything resolving them reads, and replayed while the key holds:
//!
//! - the file's content, and where it sits in its crate's module tree;
//! - what every crate its crate can reach declares (each file's items and `use`s), as
//!   paths resolve through them and a method call may land in any of them;
//! - the workspace's crates, as they name each other and tell apart those of one id.
//!
//! A body edit changes one key; a new item changes those of its crate and of the crates
//! that can reach it.

use std::fmt::Write as _;
use std::sync::Arc;

use rustc_hash::FxHashMap;
use semguard_cache::Digest;
use semguard_graph::{Location, RefKind, Reference, SymbolIx};
use serde::{Deserialize, Serialize};

use super::{Builder, Target};
use crate::summary::{FileSummary, Item, Use};

/// What resolving an instance's references depends on, besides the summaries: bump it
/// when resolution changes.
const VERSION: u32 = 1;

/// What resolving one instance found, with the symbols named by id, so it means the same
/// in another run's graph.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    names: Vec<Name>,
    refs: Vec<RecordedRef>,
    unresolved: Vec<RecordedUnresolved>,
}

/// A reference an entry recorded. Its ends index the entry's names; its kind indexes
/// [`KINDS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RecordedRef {
    from: u32,
    to: u32,
    kind: u8,
    line: u32,
}

/// A path an entry recorded as naming nothing known, written in the symbol `from`
/// indexes in the entry's names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RecordedUnresolved {
    from: u32,
    path: String,
    line: u32,
}

/// A symbol as an entry names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
enum Name {
    Symbol(String),
    External(Vec<String>),
}

/// Every instance's entry, by its key.
pub type Resolutions = FxHashMap<String, Entry>;

/// What resolving every instance's references found, by instance key, and how many
/// instances were replayed rather than resolved.
pub(super) struct Referenced {
    pub(super) resolutions: Resolutions,
    pub(super) replayed: usize,
}

/// An entry being written while an instance is resolved.
#[derive(Default)]
pub(super) struct Recording {
    entry: Entry,
    names: FxHashMap<Name, u32>,
}

impl Recording {
    fn name(&mut self, name: Name) -> u32 {
        if let Some(&at) = self.names.get(&name) {
            return at;
        }
        let at = u32::try_from(self.entry.names.len()).expect("fewer than 2^32 names");
        self.entry.names.push(name.clone());
        self.names.insert(name, at);
        at
    }

    pub(super) fn finish(self) -> Entry {
        self.entry
    }
}

/// The digest of what a file declares: what resolving other files reads of it. Lines are
/// left out: no symbol's id is made of one, and where an item is written reaches only its
/// own file's facts, so adding a line above it changes no other file's resolution.
///
/// A summary keeps it, computed when the file is parsed: changing it changes what every
/// cached summary should hold, so bump [`crate::summary::VERSION`] with it.
#[must_use]
pub fn interface(summary: &FileSummary) -> Digest {
    let items: Vec<Item> = summary
        .items
        .iter()
        .map(|item| Item {
            line: 0,
            byte_start: 0,
            ..item.clone()
        })
        .collect();
    let uses: Vec<Use> = summary
        .uses
        .iter()
        .map(|written| Use {
            line: 0,
            ..written.clone()
        })
        .collect();
    let declared = (&items, &uses, &summary.error);
    Digest::of_bytes(&postcard::to_stdvec(&declared).unwrap_or_default())
}

impl Builder<'_> {
    /// Each instance's key: the same, run to run, only if resolving it would find the same.
    pub(super) fn keys(&self) -> Vec<String> {
        let crates = &self.tree.crates;
        let mut workspace = String::new();
        for krate in crates {
            let mut externs: Vec<_> = krate.externs.iter().collect();
            externs.sort();
            writeln!(workspace, "{}\0{externs:?}", krate.id).expect("a string takes any write");
        }
        let workspace = Digest::of_bytes(workspace.as_bytes());
        // What each crate declares, file by file in module order.
        let mut declared: Vec<Vec<u8>> = vec![Vec::new(); crates.len()];
        let mut modules: Vec<String> = Vec::with_capacity(self.tree.instances.len());
        for (at, instance) in self.tree.instances.iter().enumerate() {
            let file = &self.tree.files[instance.file];
            let module = self.instance_modules[at]
                .map_or_else(String::new, |ix| self.graph.symbol(ix).id.to_string());
            let summary = file
                .summary
                .interface
                .unwrap_or_else(|| interface(&file.summary));
            let bytes = &mut declared[instance.krate];
            bytes.extend_from_slice(file.name.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(module.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(summary.as_ref());
            modules.push(module);
        }
        let declared: Vec<Digest> = declared
            .iter()
            .map(|bytes| Digest::of_bytes(bytes))
            .collect();
        let seen: Vec<Digest> = self
            .reachable_crates()
            .iter()
            .map(|reached| {
                let mut reached: Vec<usize> = reached.iter().copied().collect();
                reached.sort_unstable();
                Digest::of_parts(reached.iter().map(|&krate| declared[krate].as_ref()))
            })
            .collect();
        let version = VERSION.to_le_bytes();
        let extractor = crate::summary::VERSION.to_le_bytes();
        self.tree
            .instances
            .iter()
            .enumerate()
            .map(|(at, instance)| {
                let file = &self.tree.files[instance.file];
                Digest::of_parts([
                    &version[..],
                    &extractor[..],
                    workspace.as_ref(),
                    file.name.as_bytes(),
                    modules[at].as_bytes(),
                    file.digest.as_ref(),
                    seen[instance.krate].as_ref(),
                ])
                .to_string()
            })
            .collect()
    }

    /// Adds what `entry` found to the graph and facts, if it's whole and every project
    /// symbol it names is still there; else adds nothing, and the instance is resolved
    /// again.
    pub(super) fn replay(&mut self, entry: &Entry, file: &Arc<str>) -> bool {
        let count = entry.names.len();
        let named = |at: u32| (at as usize) < count;
        let whole = entry.refs.iter().all(|recorded| {
            named(recorded.from) && named(recorded.to) && usize::from(recorded.kind) < KINDS.len()
        }) && entry.unresolved.iter().all(|recorded| named(recorded.from));
        let found: Option<Vec<Option<SymbolIx>>> = entry
            .names
            .iter()
            .map(|name| match name {
                Name::Symbol(id) => self.graph.get(id).map(Some),
                Name::External(_) => Some(None),
            })
            .collect();
        let (true, Some(found)) = (whole, found) else {
            return false;
        };
        let symbols: Vec<SymbolIx> = entry
            .names
            .iter()
            .zip(found)
            .map(|(name, ix)| match (name, ix) {
                (Name::External(path), None) => self.graph.external(path),
                (_, ix) => ix.expect("every project symbol was found"),
            })
            .collect();
        for recorded in &entry.refs {
            self.graph.add_ref(Reference {
                from: symbols[recorded.from as usize],
                to: symbols[recorded.to as usize],
                kind: KINDS[usize::from(recorded.kind)],
                site: Location {
                    file: Arc::clone(file),
                    line: recorded.line,
                },
            });
        }
        for recorded in &entry.unresolved {
            let from = symbols[recorded.from as usize];
            self.unresolved(from, &recorded.path, file, recorded.line);
        }
        true
    }

    /// Records a reference from `from` to `to` in `recording`.
    pub(super) fn record_ref(
        &self,
        recording: &mut Recording,
        from: SymbolIx,
        to: &Target,
        kind: RefKind,
        line: u32,
    ) {
        let from = recording.name(Name::Symbol(self.graph.symbol(from).id.to_string()));
        let to = match to {
            Target::Symbol(ix) => Name::Symbol(self.graph.symbol(*ix).id.to_string()),
            Target::External(path) => Name::External(path.clone()),
        };
        let to = recording.name(to);
        recording.entry.refs.push(RecordedRef {
            from,
            to,
            kind: code_of(kind),
            line,
        });
    }

    /// Records a path from `from` that resolved to nothing.
    pub(super) fn record_unresolved(
        &self,
        recording: &mut Recording,
        from: SymbolIx,
        path: &str,
        line: u32,
    ) {
        let from = recording.name(Name::Symbol(self.graph.symbol(from).id.to_string()));
        recording.entry.unresolved.push(RecordedUnresolved {
            from,
            path: path.to_owned(),
            line,
        });
    }
}

const KINDS: [RefKind; 7] = [
    RefKind::Use,
    RefKind::Call,
    RefKind::Type,
    RefKind::Value,
    RefKind::Macro,
    RefKind::Impl,
    RefKind::Method,
];

fn code_of(kind: RefKind) -> u8 {
    let at = KINDS.iter().position(|&known| known == kind);
    u8::try_from(at.expect("every kind is listed")).expect("fewer than 256 kinds")
}
