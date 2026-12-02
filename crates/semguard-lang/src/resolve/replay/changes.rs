//! What changed of a file between two checks (RFD0021): what another file's lookups may
//! find in it, and where each of its declarations went.
//!
//! What decides that something didn't change is compared whole. Names are hashed only to
//! tell which files may look one up, where a collision only resolves a file again.

use std::hash::{Hash as _, Hasher as _};
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use semguard_cache::Digest;

use super::index;
use crate::resolve::File;
use crate::summary::{DeclKind, FileSummary, Import};

/// What resolving a file, and the files that look names up in it, reads of its content.
#[derive(Debug)]
pub(super) struct Shape {
    /// What the file was, summarized: what another file's lookups may find in it.
    pub(super) summary: Arc<FileSummary>,
    /// The digest of what it declares, in order: the same if no declaration or import
    /// changed.
    pub(super) interface: Digest,
    /// The name other files find it by, if it's a module of its own (Python): its stem,
    /// or its package's for an `__init__.py`.
    pub(super) module: Option<u64>,
    /// What each of its imports reads and binds, if it's a module of its own.
    imports: Vec<Imported>,
    /// Every name resolving it may look up, by its hash, sorted.
    looks_up: Vec<u64>,
}

/// What a module's import reads to find what it names, and what it binds there.
#[derive(Debug)]
struct Imported {
    /// The names of its path, and of its file's directories if it's relative.
    reads: Vec<u64>,
    /// The name it binds; none for a `*` import, which brings what its module has.
    binds: Option<u64>,
}

/// The hash a name is looked up by.
fn name(text: &str) -> u64 {
    let mut hasher = FxHasher::default();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Shape {
    /// What `file` is, to the lookups of the files that look names up in it: a module of
    /// its own that other files import by its name, whose imports are its members, if
    /// `modules`.
    pub(super) fn of(file: &File<'_>, modules: bool) -> Self {
        let summary = file.summary;
        let mut looks_up: Vec<u64> = Vec::new();
        for decl in &summary.decls {
            looks_up.extend(decl.name.split('.').map(name));
            if let Some(namespace) = &decl.namespace {
                looks_up.extend(namespace.split('.').map(name));
            }
        }
        for import in &summary.imports {
            let written = import.path.iter().chain(&import.alias);
            looks_up.extend(written.map(|text| name(text)));
        }
        for written in &summary.refs {
            looks_up.extend(written.path.iter().map(|segment| name(segment)));
        }
        for call in &summary.calls {
            looks_up.push(name(&call.name));
        }
        let (module, imports) = if modules {
            let directories: Vec<u64> = file.name.split('/').rev().skip(1).map(name).collect();
            // Where it is names its module, and the package a relative import starts in.
            looks_up.extend(directories.iter().copied());
            let module = module_name(file.name);
            looks_up.push(module);
            let imports = summary
                .imports
                .iter()
                .map(|import| Imported::of(import, &directories))
                .collect();
            (Some(module), imports)
        } else {
            (None, Vec::new())
        };
        looks_up.sort_unstable();
        looks_up.dedup();
        Self {
            summary: Arc::clone(summary),
            interface: interface(summary),
            module,
            imports,
            looks_up,
        }
    }

    /// Whether resolving the file may look `names` up.
    pub(super) fn looks_up_any(&self, names: &FxHashSet<u64>) -> bool {
        if names.len() < self.looks_up.len() {
            names
                .iter()
                .any(|name| self.looks_up.binary_search(name).is_ok())
        } else {
            self.looks_up.iter().any(|name| names.contains(name))
        }
    }
}

impl Imported {
    fn of(import: &Import, directories: &[u64]) -> Self {
        let mut reads: Vec<u64> = import.path.iter().map(|segment| name(segment)).collect();
        if import.level > 0 {
            reads.extend_from_slice(directories);
        }
        let binds = if import.is_static {
            None
        } else {
            bound(import).map(name)
        };
        Self { reads, binds }
    }
}

/// The last name of the module a file is: its stem, or its directory's for an
/// `__init__.py`.
fn module_name(path: &str) -> u64 {
    let mut parts = path.rsplit('/');
    let file = parts.next().unwrap_or(path);
    let stem = file.split_once('.').map_or(file, |(stem, _)| stem);
    match (stem, parts.next()) {
        ("__init__", Some(package)) => name(package),
        _ => name(stem),
    }
}

/// The name an import binds in its module: its alias, else its path's first (`import
/// os.path` binds `os`).
fn bound(import: &Import) -> Option<&str> {
    import
        .alias
        .as_deref()
        .or_else(|| import.path.first().map(String::as_str))
}

/// The digest of what `summary` declares, in order. Lines are left out: no symbol's id is
/// made of one, and where a declaration is written reaches only its own file's facts, so
/// adding a line above it changes no other file's resolution.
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

/// What changed of a file, as another file's lookups see it.
pub(super) struct Differences {
    /// Each name whose declarations aren't what they were, in order (a lookup finds the
    /// first of a name); and, if the file is a module, each name whose imports aren't.
    pub(super) names: Vec<u64>,
    /// Whether its `*` imports aren't what they were, if it's a module.
    pub(super) stars: bool,
}

/// What changed of a file from `old` to `new`, of its imports too if it's a module of its
/// own whose imports are its members (`modules`).
pub(super) fn differ(old: &FileSummary, new: &FileSummary, modules: bool) -> Differences {
    let [old_whats, new_whats] = what_each([old, new]);
    let mut names: Vec<u64> = Vec::new();
    for changed in changed(&declared(old, &old_whats), &declared(new, &new_whats)) {
        names.extend(changed.split('.').map(name));
    }
    if !modules {
        return Differences {
            names,
            stars: false,
        };
    }
    names.extend(
        changed(&bound_by(old), &bound_by(new))
            .into_iter()
            .map(name),
    );
    Differences {
        names,
        stars: stars(old) != stars(new),
    }
}

/// What a declaration is, for telling whether it's the one it was.
#[derive(PartialEq, Eq, Hash)]
struct DeclKey<'s> {
    kind: DeclKind,
    name: &'s str,
    namespace: Option<&'s str>,
    /// What its parent is, as [`what_each`] numbers it.
    parent: Option<u32>,
}

/// What an import is, for telling whether it's the one it was.
#[derive(PartialEq, Eq)]
struct ImportKey<'s> {
    path: &'s [String],
    alias: Option<&'s str>,
    /// Whether it's `*` (Python) or `using static` (C#).
    is_static: bool,
    level: u32,
}

impl<'s> ImportKey<'s> {
    fn of(import: &'s Import) -> Self {
        Self {
            path: &import.path,
            alias: import.alias.as_deref(),
            is_static: import.is_static,
            level: import.level,
        }
    }
}

/// Each declaration of `summaries`, as what it is: the same number for two declarations
/// alike, in either summary, and for no others.
fn what_each<'s>(summaries: [&'s FileSummary; 2]) -> [Vec<u32>; 2] {
    let mut known: FxHashMap<DeclKey<'s>, u32> = FxHashMap::default();
    summaries.map(|summary| {
        let mut whats: Vec<u32> = Vec::with_capacity(summary.decls.len());
        for decl in &summary.decls {
            let key = DeclKey {
                kind: decl.kind,
                name: &decl.name,
                namespace: decl.namespace.as_deref(),
                // A parent is declared before its members.
                parent: decl.parent.and_then(|at| whats.get(at as usize).copied()),
            };
            let next = index(known.len());
            whats.push(*known.entry(key).or_insert(next));
        }
        whats
    })
}

/// Each name's declarations, as what each is, in order.
fn declared<'s>(summary: &'s FileSummary, whats: &[u32]) -> FxHashMap<&'s str, Vec<u32>> {
    let mut by_name: FxHashMap<&str, Vec<u32>> = FxHashMap::default();
    for (decl, what) in summary.decls.iter().zip(whats) {
        by_name.entry(&decl.name).or_default().push(*what);
    }
    by_name
}

/// The `*` imports, in order.
fn stars(summary: &FileSummary) -> Vec<ImportKey<'_>> {
    let stars = summary.imports.iter().filter(|import| import.is_static);
    stars.map(ImportKey::of).collect()
}

/// Each name the other imports bind, with those imports, in order.
fn bound_by(summary: &FileSummary) -> FxHashMap<&str, Vec<ImportKey<'_>>> {
    let mut by_name: FxHashMap<&str, Vec<ImportKey<'_>>> = FxHashMap::default();
    for import in summary.imports.iter().filter(|import| !import.is_static) {
        if let Some(name) = bound(import) {
            by_name.entry(name).or_default().push(ImportKey::of(import));
        }
    }
    by_name
}

/// The names whose items in `old` and `new` aren't the same, in order.
fn changed<'s, T: PartialEq>(
    old: &FxHashMap<&'s str, Vec<T>>,
    new: &FxHashMap<&'s str, Vec<T>>,
) -> Vec<&'s str> {
    let mut changed: Vec<&str> = old
        .iter()
        .filter(|(name, items)| new.get(*name) != Some(*items))
        .map(|(name, _)| *name)
        .collect();
    changed.extend(new.keys().filter(|name| !old.contains_key(*name)));
    changed
}

/// A lookup through modules that may find something else now: of a name in a module, of
/// anything in a module (its `*` imports changed), or of a module (one appeared or went).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Through {
    Name { module: u64, name: u64 },
    Anything { module: u64 },
    Module { name: u64 },
}

impl Through {
    /// The name a file that may look this up writes.
    const fn written(self) -> u64 {
        match self {
            Self::Name { name, .. } | Self::Module { name } => name,
            Self::Anything { module } => module,
        }
    }
}

/// What one round of [`through_imports`] reaches imports with.
#[derive(Default)]
struct Round {
    /// Each module's names that may find something else now, by its name.
    names: FxHashMap<u64, FxHashSet<u64>>,
    /// The names of the modules anything in which may find something else now, or that
    /// appeared or went.
    anything: FxHashSet<u64>,
}

impl Round {
    fn of(changed: &[Through]) -> Self {
        let mut round = Self::default();
        for through in changed {
            match *through {
                Through::Name { module, name } => {
                    round.names.entry(module).or_default().insert(name);
                }
                Through::Anything { module } | Through::Module { name: module } => {
                    round.anything.insert(module);
                }
            }
        }
        round
    }

    /// What the imports of the file `shape` is change there, if it's a module.
    fn through_module(&self, shape: &Shape, found: &mut Vec<Through>) {
        let Some(module) = shape.module else {
            return;
        };
        for import in &shape.imports {
            self.through(module, import, found);
        }
    }

    /// What `import`, of the module named `module`, changes there: what it binds, if it
    /// reads something that changed; or, for a `*` import, what it brings that changed.
    fn through(&self, module: u64, import: &Imported, found: &mut Vec<Through>) {
        let anything = import.reads.iter().any(|read| self.anything.contains(read));
        let reached = import.reads.iter().filter_map(|read| self.names.get(read));
        match import.binds {
            Some(name) => {
                let mut reached = reached;
                if anything || reached.any(|names| import.reads.iter().any(|n| names.contains(n))) {
                    found.push(Through::Name { module, name });
                }
            }
            None if anything => found.push(Through::Anything { module }),
            None => {
                let brought = reached.flatten();
                found.extend(brought.map(|&name| Through::Name { module, name }));
            }
        }
    }
}

/// Adds to `names` what each of `changed` changes through the imports of `shapes`' modules:
/// what an import that reads one binds, or what a `*` import that reads one brings, until
/// nothing more changes. Each round reads every import once, whatever changed.
pub(super) fn through_imports(
    shapes: &[Arc<Shape>],
    changed: Vec<Through>,
    names: &mut FxHashSet<u64>,
) {
    names.extend(changed.iter().map(|through| through.written()));
    let mut seen: FxHashSet<Through> = changed.iter().copied().collect();
    let mut round = changed;
    let mut found: Vec<Through> = Vec::new();
    while !round.is_empty() {
        let reaching = Round::of(&round);
        round.clear();
        for shape in shapes {
            reaching.through_module(shape, &mut found);
        }
        for next in found.drain(..) {
            if seen.insert(next) {
                names.insert(next.written());
                round.push(next);
            }
        }
    }
}

/// The how-manyth declaration that is `what`, in a file.
#[derive(PartialEq, Eq, Hash)]
struct Nth {
    what: u32,
    nth: u32,
}

/// Each of `old`'s places (0 for the file, 1 + a declaration's index), the place in `new`
/// of the declaration that is what it was, the how-manyth of those it was.
pub(super) fn moved(old: &FileSummary, new: &FileSummary) -> Vec<Option<u32>> {
    let [old_whats, new_whats] = what_each([old, new]);
    let now: FxHashMap<Nth, u32> = nths(&new_whats)
        .into_iter()
        .enumerate()
        .map(|(at, nth)| (nth, index(at + 1)))
        .collect();
    let mut places = vec![Some(0)];
    places.extend(nths(&old_whats).iter().map(|nth| now.get(nth).copied()));
    places
}

/// Each of `whats`, as the how-manyth of what it is.
fn nths(whats: &[u32]) -> Vec<Nth> {
    let mut seen: FxHashMap<u32, u32> = FxHashMap::default();
    whats
        .iter()
        .map(|&what| {
            let count = seen.entry(what).or_default();
            let nth = Nth { what, nth: *count };
            *count += 1;
            nth
        })
        .collect()
}
