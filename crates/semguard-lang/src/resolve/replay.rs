//! Resolving only what changed (RFD0020, RFD0021): RFD0007's replay, for every language
//! whose names [`super::resolve`] looks up. What resolving each file found is kept for the
//! next check in the same process (`semguard server`), and replayed unless something it may
//! have read changed:
//!
//! - the file: its content, its name, its unit, and the language's units;
//! - what a name it may look up names. Resolving a file looks names up by the names it
//!   writes: its references' and imports' segments, the methods it calls, and what its
//!   declarations are named and the namespaces they're in. What another file declares
//!   reaches it through those names alone, except in Python: there a file is a module,
//!   found by its name, whose imports are its members, so a lookup goes on through what
//!   other modules import.
//!
//! So a check finds what changed of each file whose declarations or imports changed
//! ([`changes`]): each name whose declarations aren't what they were, in order (a lookup
//! finds the first of a name); and, of a Python module, each name it binds by an import
//! that isn't what it was, whether it's there at all, and what each import that reads
//! something that changed, in any module, binds or brings in turn. A C# namespace that
//! appears or goes changes no lookup by itself: a lookup that goes into a namespace and
//! finds no type there goes on as if it hadn't, so only a type in it changes what it
//! finds, and that type's name changed.
//!
//! A recorded reference names its ends by their file and their place in it, so what one
//! file adds moves no other file's. A file that changed what it declares has its
//! declarations matched to what they were by what each is: its kind, name, namespace and
//! parent, and the how-manyth of those it is.
//!
//! What a check found is kept in memory for the next check in the same process, never on
//! disk: a check in its own process resolves everything, which costs less than reading and
//! writing what every file resolved to.

mod changes;

use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};
use semguard_cache::Digest;
use semguard_graph::{Graph, Location, RefKind, Reference, SymbolIx};

use super::{File, Placed};
use crate::summary::FileSummary;
use crate::unit::Unit;
use changes::{Differences, Shape, Through, differ, moved, through_imports};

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
    /// …of it and what it's in: its name, unit, and the language's units…
    own: Digest,
    /// …and what resolving it and other files reads of its content.
    shape: Arc<Shape>,
    /// What resolving it found, unless a reference it found couldn't be recorded.
    entry: Option<Arc<Entry>>,
}

/// What resolving one file added to the graph: each reference, with its ends by their
/// file and their place in it, or as an external path.
#[derive(Debug, Default)]
pub(super) struct Entry {
    /// The files its references end in, by name.
    files: Vec<Arc<str>>,
    refs: Vec<Recorded>,
    externals: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
struct Recorded {
    /// Its start's place in the file: 0 for the file, 1 + a declaration's index.
    from: u32,
    to: End,
    kind: RefKind,
    line: u32,
}

/// An end of a recorded reference.
#[derive(Debug, Clone, Copy)]
enum End {
    /// A unit, by its index.
    Unit(u32),
    /// The symbol at `place` in the entry's file of index `file`: 0 for the file, 1 + a
    /// declaration's index.
    Placed { file: u32, place: u32 },
    /// The external symbol at the entry's path of this index.
    External(u32),
}

/// Where a symbol a language placed is.
#[derive(Debug, Clone, Copy)]
enum Owner {
    Unit(u32),
    /// The file of this index, at this place in it.
    File {
        file: u32,
        place: u32,
    },
}

/// Where a language's symbols are: each placed symbol's owner, from `first`, and each
/// file's, by name.
pub(super) struct Layout<'p> {
    first: usize,
    owners: Vec<Owner>,
    units: &'p [SymbolIx],
    placed: &'p [Placed],
    by_name: FxHashMap<&'p str, u32>,
}

impl<'p> Layout<'p> {
    /// The layout of `units`, then `placed`, each of `files`, placed in order from
    /// `first`.
    pub(super) fn new(
        first: usize,
        units: &'p [SymbolIx],
        files: &'p [File<'p>],
        placed: &'p [Placed],
    ) -> Self {
        let mut owners: Vec<Owner> = Vec::new();
        for unit in 0..units.len() {
            owners.push(Owner::Unit(index(unit)));
        }
        for (file, placed) in placed.iter().enumerate() {
            for place in 0..=placed.decls.len() {
                owners.push(Owner::File {
                    file: index(file),
                    place: index(place),
                });
            }
        }
        let by_name = files
            .iter()
            .enumerate()
            .map(|(at, file)| (file.name, index(at)))
            .collect();
        Self {
            first,
            owners,
            units,
            placed,
            by_name,
        }
    }

    fn owner(&self, symbol: SymbolIx) -> Option<Owner> {
        let at = symbol.index().checked_sub(self.first)?;
        self.owners.get(at).copied()
    }

    /// The symbol at `place` in the file of index `file`.
    fn symbol(&self, file: u32, place: u32) -> Option<SymbolIx> {
        let placed = self.placed.get(file as usize)?;
        match place {
            0 => Some(placed.file),
            _ => placed.decls.get(place as usize - 1).copied(),
        }
    }
}

/// An index of a slice, which has fewer than 2^32 elements: a graph does.
fn index(at: usize) -> u32 {
    u32::try_from(at).expect("fewer than 2^32 symbols")
}

/// What resolving a file is recording, while it's resolved.
#[derive(Debug)]
pub(super) struct Recording {
    /// The file's index.
    file: u32,
    entry: Entry,
    files: FxHashMap<u32, u32>,
    externals: FxHashMap<Vec<String>, u32>,
    /// A reference that couldn't be recorded: the file isn't replayed.
    broken: bool,
}

impl Recording {
    pub(super) fn of(file: usize) -> Self {
        Self {
            file: index(file),
            entry: Entry::default(),
            files: FxHashMap::default(),
            externals: FxHashMap::default(),
            broken: false,
        }
    }

    /// Records a reference from the placed `from` to the placed `to`.
    pub(super) fn placed(
        &mut self,
        layout: &Layout<'_>,
        from: SymbolIx,
        to: SymbolIx,
        kind: RefKind,
        line: u32,
    ) {
        let to = match layout.owner(to) {
            Some(Owner::Unit(unit)) => End::Unit(unit),
            Some(Owner::File { file, place }) => {
                let next = index(self.entry.files.len());
                let at = *self.files.entry(file).or_insert(next);
                if at == next {
                    let path = Arc::clone(&layout.placed[file as usize].path);
                    self.entry.files.push(path);
                }
                End::Placed { file: at, place }
            }
            None => {
                self.broken = true;
                return;
            }
        };
        self.record(layout, from, to, kind, line);
    }

    /// Records a reference from the placed `from` to the external symbol at `path`.
    pub(super) fn external(
        &mut self,
        layout: &Layout<'_>,
        from: SymbolIx,
        path: &[String],
        kind: RefKind,
        line: u32,
    ) {
        let at = if let Some(&at) = self.externals.get(path) {
            at
        } else {
            let at = index(self.entry.externals.len());
            self.entry.externals.push(path.to_vec());
            self.externals.insert(path.to_vec(), at);
            at
        };
        self.record(layout, from, End::External(at), kind, line);
    }

    fn record(&mut self, layout: &Layout<'_>, from: SymbolIx, to: End, kind: RefKind, line: u32) {
        match layout.owner(from) {
            Some(Owner::File { file, place }) if file == self.file => {
                self.entry.refs.push(Recorded {
                    from: place,
                    to,
                    kind,
                    line,
                });
            }
            _ => self.broken = true,
        }
    }
}

/// What this check replays of the last: each file's own key and shape, and the names
/// whose lookups may find something else now.
pub(super) struct Plan<'l> {
    last: Option<&'l Resolutions>,
    owns: Vec<Digest>,
    shapes: Vec<Arc<Shape>>,
    /// Whether each file is a module of its own, which other files import by its name and
    /// whose imports are its members (Python).
    modules: bool,
    /// The names whose lookups may find something else than the last check's did.
    changed: FxHashSet<u64>,
    /// How each file whose declarations changed has them now, by what they were: each
    /// declaration's place then, its place now.
    moved: FxHashMap<u32, Vec<Option<u32>>>,
}

impl<'l> Plan<'l> {
    /// What to replay of `last`, for `files` of `units`, each a module of its own if
    /// `modules`.
    pub(super) fn new(
        units: &[Unit],
        files: &[File<'_>],
        last: Option<&'l Resolutions>,
        modules: bool,
    ) -> Self {
        let mut parts: Vec<&[u8]> = Vec::with_capacity(units.len() * 3);
        for unit in units {
            parts.extend([
                unit.id.as_bytes(),
                unit.name.as_bytes(),
                unit.dir.as_bytes(),
            ]);
        }
        let units = Digest::of_parts(parts);
        let owns = files
            .iter()
            .map(|file| {
                let at = (file.unit as u64).to_le_bytes();
                Digest::of_parts([
                    units.as_ref(),
                    file.name.as_bytes(),
                    &at[..],
                    file.digest.as_ref(),
                ])
            })
            .collect();
        let shapes: Vec<Arc<Shape>> = files
            .iter()
            .map(|file| {
                last.and_then(|last| last.files.get(file.name))
                    .filter(|resolved| resolved.content == file.digest)
                    .map_or_else(
                        || Arc::new(Shape::of(file, modules)),
                        |resolved| Arc::clone(&resolved.shape),
                    )
            })
            .collect();
        let mut plan = Self {
            last,
            owns,
            shapes,
            modules,
            changed: FxHashSet::default(),
            moved: FxHashMap::default(),
        };
        if let Some(last) = last {
            plan.changed = plan.changes(files, last);
        }
        plan
    }

    /// The names whose lookups may find something else than `last`'s did, and how the
    /// declarations of each file that changed them moved.
    fn changes(&mut self, files: &[File<'_>], last: &Resolutions) -> FxHashSet<u64> {
        let none = FileSummary::default();
        let mut changes = Changes::default();
        let mut current: FxHashSet<&str> = FxHashSet::default();
        for (at, (file, shape)) in files.iter().zip(&self.shapes).enumerate() {
            current.insert(file.name);
            match last.files.get(file.name) {
                Some(resolved) if resolved.shape.interface == shape.interface => {}
                Some(resolved) => {
                    let (old, new) = (&resolved.shape.summary, &shape.summary);
                    changes.differ(shape, differ(old, new, self.modules));
                    self.moved.insert(index(at), moved(old, new));
                }
                None => {
                    changes.appeared(shape);
                    changes.differ(shape, differ(&none, &shape.summary, self.modules));
                }
            }
        }
        for (name, resolved) in &last.files {
            if !current.contains(&**name) {
                let shape = &resolved.shape;
                changes.appeared(shape);
                changes.differ(shape, differ(&shape.summary, &none, self.modules));
            }
        }
        let Changes { mut names, through } = changes;
        through_imports(&self.shapes, through, &mut names);
        names
    }

    /// What the last check found of the file of index `at`, if nothing resolving it may
    /// read changed.
    pub(super) fn entry(&self, at: usize, file: &File<'_>) -> Option<&'l Arc<Entry>> {
        let resolved = self.last?.files.get(file.name)?;
        let unchanged =
            resolved.own == self.owns[at] && !self.shapes[at].looks_up_any(&self.changed);
        resolved.entry.as_ref().filter(|_| unchanged)
    }

    /// The place now of what was at `place` in the file of index `file`.
    fn place(&self, file: u32, place: u32) -> Option<u32> {
        match self.moved.get(&file) {
            Some(moved) => moved.get(place as usize).copied().flatten(),
            None => Some(place),
        }
    }
}

/// What changed between two checks: the names whose lookups may find something else now,
/// and the lookups through modules that may.
#[derive(Default)]
struct Changes {
    names: FxHashSet<u64>,
    through: Vec<Through>,
}

impl Changes {
    /// Adds what changed of the file `shape` is: of a module, each change is one of what a
    /// lookup through it finds.
    fn differ(&mut self, shape: &Shape, differences: Differences) {
        if let Some(module) = shape.module {
            let names = differences.names.iter();
            self.through
                .extend(names.map(|&name| Through::Name { module, name }));
            if differences.stars {
                self.through.push(Through::Anything { module });
            }
        }
        self.names.extend(differences.names);
    }

    /// Adds a file that appeared or went: a module, found by its name.
    fn appeared(&mut self, shape: &Shape) {
        if let Some(name) = shape.module {
            self.through.push(Through::Module { name });
        }
    }
}

/// How a file's entry was replayed.
pub(super) enum Replayed {
    /// As it was.
    Same,
    /// With some of its ends moved: what the next check replays.
    Moved(Entry),
}

/// Where a replayed reference starts and ends in this check.
struct Ends {
    from: SymbolIx,
    to: Target,
}

/// Where a replayed reference ends in this check.
enum Target {
    Symbol(SymbolIx),
    /// The external symbol at the entry's path of this index.
    External(u32),
}

/// Adds what `entry` found of the file of index `at` to `graph`, its ends where `plan` says
/// they are now; `None`, adding nothing, if one isn't there.
pub(super) fn replay(
    graph: &mut Graph,
    layout: &Layout<'_>,
    plan: &Plan<'_>,
    at: usize,
    entry: &Entry,
) -> Option<Replayed> {
    let own = index(at);
    let files: Vec<u32> = entry
        .files
        .iter()
        .map(|name| layout.by_name.get(&**name).copied())
        .collect::<Option<_>>()?;
    let ends_moved = files.iter().any(|file| plan.moved.contains_key(file));
    // Each end where it is now, before anything is added.
    let mut ends: Vec<Ends> = Vec::with_capacity(entry.refs.len());
    let mut now: Vec<Recorded> = Vec::new();
    for recorded in &entry.refs {
        let from = layout.symbol(own, recorded.from)?;
        let (to, target) = match recorded.to {
            End::Unit(unit) => (
                recorded.to,
                Target::Symbol(*layout.units.get(unit as usize)?),
            ),
            End::Placed { file, place } => {
                let place = plan.place(files[file as usize], place)?;
                let symbol = layout.symbol(files[file as usize], place)?;
                (End::Placed { file, place }, Target::Symbol(symbol))
            }
            End::External(path) => {
                entry.externals.get(path as usize)?;
                (recorded.to, Target::External(path))
            }
        };
        ends.push(Ends { from, to: target });
        if ends_moved {
            now.push(Recorded { to, ..*recorded });
        }
    }
    let externals: Vec<SymbolIx> = entry
        .externals
        .iter()
        .map(|path| graph.external_in(path, "."))
        .collect();
    let path = &layout.placed[at].path;
    for (recorded, Ends { from, to }) in entry.refs.iter().zip(ends) {
        let to = match to {
            Target::Symbol(symbol) => symbol,
            Target::External(path) => externals[path as usize],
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
    if !ends_moved {
        return Some(Replayed::Same);
    }
    Some(Replayed::Moved(Entry {
        files: entry.files.clone(),
        refs: now,
        externals: entry.externals.clone(),
    }))
}

/// Builds what a check leaves for the next: each file's entry, with what it was found
/// from.
pub(super) struct Leaving<'p> {
    plan: Plan<'p>,
    resolutions: Resolutions,
}

impl<'p> Leaving<'p> {
    pub(super) fn new(plan: Plan<'p>) -> Self {
        Self {
            plan,
            resolutions: Resolutions::default(),
        }
    }

    pub(super) const fn plan(&self) -> &Plan<'p> {
        &self.plan
    }

    /// Keeps what resolving the file of index `at` found, and what it was found from: what
    /// it is is kept even if what it found can't be, for the next check to see what
    /// changed.
    pub(super) fn resolved(&mut self, at: usize, file: &File<'_>, recording: Recording) {
        let entry = (!recording.broken).then(|| Arc::new(recording.entry));
        self.keep(at, file, entry);
    }

    pub(super) fn replayed(&mut self, at: usize, file: &File<'_>, entry: Arc<Entry>) {
        self.resolutions.replayed += 1;
        self.keep(at, file, Some(entry));
    }

    fn keep(&mut self, at: usize, file: &File<'_>, entry: Option<Arc<Entry>>) {
        let resolved = Resolved {
            content: file.digest,
            own: self.plan.owns[at],
            shape: Arc::clone(&self.plan.shapes[at]),
            entry,
        };
        self.resolutions.files.insert(file.name.into(), resolved);
    }

    pub(super) fn finish(self) -> Resolutions {
        self.resolutions
    }
}
