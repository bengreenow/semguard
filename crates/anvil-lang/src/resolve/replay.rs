//! Resolving only what changed (RFD0020): RFD0007's replay, for every language whose names
//! [`super::resolve`] looks up. Each file's references are kept under a key made of
//! everything resolving them reads, and replayed while the key holds:
//!
//! - the file's content, and its name;
//! - what every file of the language declares (each one's declarations and imports,
//!   without their lines), and which unit each is in, as names resolve through them and a
//!   method call may land in any of them;
//! - the language's units.
//!
//! A body edit changes one key; a new declaration, or a new file, changes them all.
//!
//! What a check found is kept in memory for the next check in the same process (`anvil
//! server`), never on disk: a check in its own process resolves everything, which costs
//! less than reading and writing what every file resolved to.

use std::sync::Arc;

use anvil_cache::Digest;
use anvil_graph::{Graph, Location, RefKind, Reference, SymbolIx};
use rustc_hash::FxHashMap;

use super::File;
use crate::summary::FileSummary;
use crate::unit::Unit;

/// What resolving a language's files found, by file, for the next check to replay.
#[derive(Debug, Default)]
pub struct Resolutions {
    files: FxHashMap<Arc<str>, Resolved>,
    /// How many files the check that found these replayed, rather than resolved.
    replayed: usize,
}

impl Resolutions {
    /// How many files the check that found these replayed, rather than resolved.
    #[must_use]
    pub const fn replayed(&self) -> usize {
        self.replayed
    }
}

/// What resolving one file found, and what it was found from.
#[derive(Debug)]
struct Resolved {
    /// The digest of the file's content…
    content: Digest,
    /// …of what it declared…
    interface: Digest,
    /// …and of everything resolving it read.
    key: Digest,
    entry: Arc<Entry>,
}

/// What resolving one file added to the graph: each reference, with its ends as their
/// place among the symbols the language's files were placed as (the same while every file
/// declares the same), or as an external path.
#[derive(Debug, Default)]
pub(super) struct Entry {
    refs: Vec<Recorded>,
    externals: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
struct Recorded {
    from: u32,
    to: End,
    kind: RefKind,
    line: u32,
}

/// An end of a recorded reference.
#[derive(Debug, Clone, Copy)]
enum End {
    /// The symbol placed at this offset from the language's first.
    Placed(u32),
    /// The external symbol at the entry's path of this index.
    External(u32),
}

/// What resolving a file is recording, while it's resolved.
#[derive(Debug, Default)]
pub(super) struct Recording {
    entry: Entry,
    externals: FxHashMap<Vec<String>, u32>,
    /// A reference that couldn't be recorded: the file isn't replayed.
    broken: bool,
}

/// Where a language's symbols are in a graph: from `first`, every symbol its units and
/// files were placed as, in order.
#[derive(Debug, Clone, Copy)]
pub(super) struct Placement {
    pub(super) first: usize,
    pub(super) end: usize,
}

impl Placement {
    fn offset(self, symbol: SymbolIx) -> Option<u32> {
        let at = symbol.index();
        (self.first..self.end)
            .contains(&at)
            .then(|| u32::try_from(at - self.first).ok())
            .flatten()
    }
}

impl Recording {
    /// Records a reference from the placed `from` to the placed `to`.
    pub(super) fn placed(
        &mut self,
        placement: Placement,
        from: SymbolIx,
        to: SymbolIx,
        kind: RefKind,
        line: u32,
    ) {
        match placement.offset(to) {
            Some(to) => self.record(placement, from, End::Placed(to), kind, line),
            None => self.broken = true,
        }
    }

    /// Records a reference from the placed `from` to the external symbol at `path`.
    pub(super) fn external(
        &mut self,
        placement: Placement,
        from: SymbolIx,
        path: &[String],
        kind: RefKind,
        line: u32,
    ) {
        let at = if let Some(&at) = self.externals.get(path) {
            at
        } else {
            let Ok(at) = u32::try_from(self.entry.externals.len()) else {
                self.broken = true;
                return;
            };
            self.entry.externals.push(path.to_vec());
            self.externals.insert(path.to_vec(), at);
            at
        };
        self.record(placement, from, End::External(at), kind, line);
    }

    fn record(&mut self, placement: Placement, from: SymbolIx, to: End, kind: RefKind, line: u32) {
        match placement.offset(from) {
            Some(from) => self.entry.refs.push(Recorded {
                from,
                to,
                kind,
                line,
            }),
            None => self.broken = true,
        }
    }
}

/// What a file is resolved under.
#[derive(Debug, Clone, Copy)]
pub(super) struct Keys {
    /// The digest of what it declares.
    interface: Digest,
    /// The digest of everything resolving it reads: the same, check to check, only if
    /// resolving it would find the same.
    pub(super) key: Digest,
}

/// Each file's keys, in order. A file whose content is what the last check resolved keeps
/// the interface it had.
pub(super) fn keys(units: &[Unit], files: &[File<'_>], last: Option<&Resolutions>) -> Vec<Keys> {
    let interfaces: Vec<Digest> = files
        .iter()
        .map(|file| {
            last.and_then(|last| last.files.get(file.name))
                .filter(|resolved| resolved.content == file.digest)
                .map_or_else(|| interface(file.summary), |resolved| resolved.interface)
        })
        .collect();
    let at: Vec<[u8; 8]> = files
        .iter()
        .map(|file| (file.unit as u64).to_le_bytes())
        .collect();
    let mut parts: Vec<&[u8]> = Vec::with_capacity(units.len() * 3 + 1 + files.len() * 3);
    for unit in units {
        parts.extend([
            unit.id.as_bytes(),
            unit.name.as_bytes(),
            unit.dir.as_bytes(),
        ]);
    }
    parts.push(b"files");
    for ((file, interface), at) in files.iter().zip(&interfaces).zip(&at) {
        parts.extend([file.name.as_bytes(), &at[..], interface.as_ref()]);
    }
    let declared = Digest::of_parts(parts);
    files
        .iter()
        .zip(interfaces)
        .map(|(file, interface)| {
            let key = Digest::of_parts([
                declared.as_ref(),
                file.name.as_bytes(),
                file.digest.as_ref(),
            ]);
            Keys { interface, key }
        })
        .collect()
}

/// The digest of what `summary` declares: all resolving other files reads of it. Lines are
/// left out: no symbol's id is made of one, and where a declaration is written reaches only
/// its own file's facts, so adding a line above it changes no other file's resolution.
fn interface(summary: &FileSummary) -> Digest {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for decl in &summary.decls {
        parts.push(vec![decl.kind as u8]);
        parts.push(decl.name.as_bytes().to_vec());
        parts.push(
            decl.parent
                .map_or_else(Vec::new, |p| p.to_le_bytes().to_vec()),
        );
        parts.push(decl.namespace.as_deref().map_or_else(Vec::new, |n| {
            let mut bytes = vec![1];
            bytes.extend_from_slice(n.as_bytes());
            bytes
        }));
    }
    parts.push(b"imports".to_vec());
    for import in &summary.imports {
        parts.push(import.path.join("\0").into_bytes());
        parts.push(import.alias.as_deref().map_or_else(Vec::new, |alias| {
            let mut bytes = vec![1];
            bytes.extend_from_slice(alias.as_bytes());
            bytes
        }));
        parts.push(vec![u8::from(import.is_static)]);
        parts.push(import.level.to_le_bytes().to_vec());
    }
    Digest::of_parts(parts.iter().map(Vec::as_slice))
}

/// What `last` found of the file `name`, if it was found under `key`.
pub(super) fn entry<'l>(
    last: Option<&'l Resolutions>,
    name: &str,
    key: Digest,
) -> Option<&'l Arc<Entry>> {
    let resolved = last?.files.get(name)?;
    (resolved.key == key).then_some(&resolved.entry)
}

/// Adds what `entry` found of the file at `path` to `graph`, its placed ends from
/// `placement`; `false`, adding nothing, if an end isn't there.
pub(super) fn replay(
    graph: &mut Graph,
    placement: Placement,
    entry: &Entry,
    path: &Arc<str>,
) -> bool {
    let placed = |offset: u32| {
        let at = placement.first + offset as usize;
        (at < placement.end).then(|| graph.symbol_at(at)).flatten()
    };
    let whole = entry.refs.iter().all(|recorded| {
        let to = match recorded.to {
            End::Placed(to) => placed(to).is_some(),
            End::External(at) => (at as usize) < entry.externals.len(),
        };
        to && placed(recorded.from).is_some()
    });
    if !whole {
        return false;
    }
    let externals: Vec<SymbolIx> = entry
        .externals
        .iter()
        .map(|path| graph.external_in(path, "."))
        .collect();
    for recorded in &entry.refs {
        let symbol = |offset: u32| {
            graph
                .symbol_at(placement.first + offset as usize)
                .expect("every placed end was found")
        };
        let from = symbol(recorded.from);
        let to = match recorded.to {
            End::Placed(to) => symbol(to),
            End::External(at) => externals[at as usize],
        };
        graph.add_ref(Reference {
            from,
            to,
            kind: recorded.kind,
            site: Location {
                file: Arc::clone(path),
                line: recorded.line,
            },
        });
    }
    true
}

/// Builds what a check leaves for the next: each file's entry, under the key it was
/// resolved or replayed under.
#[derive(Debug, Default)]
pub(super) struct Leaving {
    resolutions: Resolutions,
}

impl Leaving {
    pub(super) fn resolved(&mut self, file: &File<'_>, keys: Keys, recording: Recording) {
        if recording.broken {
            return;
        }
        self.keep(file, keys, Arc::new(recording.entry));
    }

    pub(super) fn replayed(&mut self, file: &File<'_>, keys: Keys, entry: Arc<Entry>) {
        self.resolutions.replayed += 1;
        self.keep(file, keys, entry);
    }

    fn keep(&mut self, file: &File<'_>, keys: Keys, entry: Arc<Entry>) {
        let resolved = Resolved {
            content: file.digest,
            interface: keys.interface,
            key: keys.key,
            entry,
        };
        self.resolutions.files.insert(file.name.into(), resolved);
    }

    pub(super) fn finish(self) -> Resolutions {
        self.resolutions
    }
}
