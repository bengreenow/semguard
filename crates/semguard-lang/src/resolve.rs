//! The graph of a project's files of one language: each unit, file and declaration as a
//! symbol, and what each name written resolves to.
//!
//! A name is looked up as its language does ([`Scopes`]), closely enough to name what a
//! reader would: first among the members of the types it's written in (with those an
//! extension or another `partial` part declares), if the language looks there, then as
//! [`Scopes::top`] says. The rest of a path is the members of what its first names
//! resolve to. A name that isn't the project's is outside it, by the path written
//! (`Date.now`, `Console.WriteLine`, `os.path.join`); a method called on a value is
//! resolved by its name only (a `method` reference to each method of that name), as
//! Rust's are.

use std::hash::Hash;
use std::sync::Arc;

use rayon::prelude::*;
use rustc_hash::{FxBuildHasher, FxHashMap};
use semguard_cache::Digest;
use semguard_graph::{Graph, Location, NewSymbol, RefKind, Reference, SymbolIx, SymbolKind};

use crate::ids::{self, base_name};

mod replay;

use crate::summary::{Decl, DeclIx, DeclKind, FileSummary, Import, NameRef, NameUse, Unknown};
use crate::unit::Unit;
pub use replay::Resolutions;
use replay::{Layout, Leaving, Plan, Recording, Replayed};

/// More methods of a name than this and a call of it is too ambiguous to be an edge
/// (`Dispose`, `ToString`, `__init__`), as in Rust.
const MAX_METHOD_CANDIDATES: usize = 8;

/// A file to resolve.
pub struct File<'a> {
    pub name: &'a str,
    /// The digest of its content.
    pub digest: Digest,
    pub unit: usize,
    /// Shared with the project's sources: what replaying keeps of a file it was made of.
    pub summary: &'a Arc<FileSummary>,
}

/// What a check does with what the last one resolved (RFD0020).
#[derive(Debug, Clone, Copy)]
pub enum Replay<'a> {
    /// Resolves every file, and keeps nothing: a check in its own process.
    Never,
    /// Replays what the last check found of each file whose key still holds, resolves the
    /// rest, and keeps what this one found for the next.
    From(Option<&'a Resolutions>),
}

/// A family's index in its [`Index`].
pub type FamilyIx = usize;

/// What a type is in the project: its declarations (an extension, or each `partial`
/// part, is one) and their members by name. A Python module is one too: its members are
/// what it declares at its top level.
#[derive(Default)]
struct Family {
    /// The one that isn't an extension, if the project declares it.
    primary: Option<SymbolIx>,
    members: FxHashMap<String, Vec<SymbolIx>>,
}

/// The project's families, by what makes declarations parts of one (`K`), and its
/// methods by name.
pub struct Index<K> {
    families: Vec<Family>,
    by_key: FxHashMap<K, FamilyIx>,
    /// Each family's declarations' family.
    family_of: FxHashMap<SymbolIx, FamilyIx>,
    methods: FxHashMap<String, Vec<SymbolIx>>,
}

impl<K> Default for Index<K> {
    fn default() -> Self {
        Self {
            families: Vec::new(),
            by_key: FxHashMap::default(),
            family_of: FxHashMap::default(),
            methods: FxHashMap::default(),
        }
    }
}

impl<K: Eq + Hash> Index<K> {
    /// An index with room for `families` families.
    fn with_capacity(families: usize) -> Self {
        Self {
            families: Vec::with_capacity(families),
            by_key: FxHashMap::with_capacity_and_hasher(families, FxBuildHasher),
            family_of: FxHashMap::with_capacity_and_hasher(families, FxBuildHasher),
            methods: FxHashMap::default(),
        }
    }

    /// The family of `key`, added if it's new.
    pub fn family(&mut self, key: K) -> FamilyIx {
        if let Some(&ix) = self.by_key.get(&key) {
            return ix;
        }
        self.families.push(Family::default());
        let ix = self.families.len() - 1;
        self.by_key.insert(key, ix);
        ix
    }

    /// The family of `key`, if the project has one.
    pub fn find(&self, key: &K) -> Option<FamilyIx> {
        self.by_key.get(key).copied()
    }

    /// Makes `symbol` a declaration of `family`, as `part` of it: its primary one if
    /// it's the first that isn't an extension.
    pub fn declare(&mut self, family: FamilyIx, symbol: SymbolIx, part: Part) {
        self.family_of.insert(symbol, family);
        let entry = &mut self.families[family];
        if part == Part::Primary && entry.primary.is_none() {
            entry.primary = Some(symbol);
        }
    }

    /// Adds `symbol` to `family`'s members named `name`.
    pub fn add_member(&mut self, family: FamilyIx, name: &str, symbol: SymbolIx) {
        let members = &mut self.families[family].members;
        members.entry(name.to_owned()).or_default().push(symbol);
    }

    /// The member `name` of `family`.
    pub fn member(&self, family: FamilyIx, name: &str) -> Option<SymbolIx> {
        self.families[family].members.get(name)?.first().copied()
    }

    /// The family `symbol` is a declaration of.
    pub fn family_of(&self, symbol: SymbolIx) -> Option<FamilyIx> {
        self.family_of.get(&symbol).copied()
    }

    /// `found`, after `at` of a path's names: its primary declaration, or the family if
    /// the project only extends it.
    pub fn start(&self, found: Option<FamilyIx>, at: usize) -> Option<Start> {
        let family = found?;
        Some(match self.families[family].primary {
            Some(symbol) => Start::Symbol { symbol, at },
            None => Start::Family { family, at },
        })
    }
}

/// What a declaration of a family is of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// What declares it: a type's declaration, a `partial` part, a module's file.
    Primary,
    /// A Swift extension: it adds members to a type declared elsewhere, if at all.
    Extension,
}

/// The path a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named<'p> {
    /// As written.
    Written(&'p [String]),
    /// What an alias stands for: `using Models = App.Models;` makes `Models.User`
    /// `App.Models.User`, `import numpy as np` makes `np.array` `numpy.array`.
    Aliased(&'p [String]),
}

impl<'p> Named<'p> {
    #[must_use]
    pub const fn path(self) -> &'p [String] {
        match self {
            Self::Written(path) | Self::Aliased(path) => path,
        }
    }
}

/// What a path's first names resolve to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// A declaration, after `at` of the path's names.
    Symbol { symbol: SymbolIx, at: usize },
    /// A type the project only extends: its members, after `at` names.
    Family { family: FamilyIx, at: usize },
}

/// Where a name is written: its file, and the declaration it's in.
pub struct Here<'a> {
    pub file: &'a File<'a>,
    pub scope: Option<DeclIx>,
    /// Each of the file's declarations' symbol.
    pub decls: &'a [SymbolIx],
    /// Each of the file's declarations' family, if it's a type's.
    pub families: &'a [Option<FamilyIx>],
    /// The file's symbol.
    pub symbol: SymbolIx,
}

/// How a language looks names up.
pub trait Scopes: Sized + Send + 'static {
    /// What makes two declarations parts of one type: in Swift, its name in its module;
    /// in C#, its full name.
    type Key: Clone + Eq + Hash + Send + 'static;
    /// What a file's imports bring into scope.
    type Imports;
    /// What a unit is: `module`, `project`, `package`.
    const UNIT: &'static str;
    /// What a file is: a `file` of its module (Swift, C#), which sees the whole module,
    /// or a `module` of its own (Python), which sees what it imports. The structure pack
    /// finds cycles among modules, not files.
    const FILE: &'static str = "file";
    /// Whether a name written in a type may name its members unqualified (Swift, C#),
    /// or only through its instance (`self.x`, Python).
    const MEMBERS_IN_SCOPE: bool = true;
    /// Whether each file is a module of its own, which other files import by its name and
    /// whose imports are its members (Python): a package re-exports what its
    /// `__init__.py` imports. Elsewhere a file is found by what it declares alone, and its
    /// imports are seen by it alone.
    const FILES_ARE_MODULES: bool = false;

    fn new(units: &[Unit]) -> Self;

    /// The key of the type `decl` of `file`, in the type keyed `outer`, if it's in one.
    fn key(&self, file: &File<'_>, decl: &Decl, outer: Option<&Self::Key>) -> Self::Key;

    /// Indexes `file`, whose symbol is `symbol`, before its declarations are.
    fn file(&mut self, index: &mut Index<Self::Key>, file: &File<'_>, symbol: SymbolIx) {
        let _ = (index, file, symbol);
    }

    /// Indexes the declaration `decl` of `file` outside any other, whose symbol is
    /// `symbol`: a type's (`family`) or not.
    fn top_level(
        &mut self,
        index: &mut Index<Self::Key>,
        file: &File<'_>,
        decl: &Decl,
        family: Option<FamilyIx>,
        symbol: SymbolIx,
    );

    /// What `file`'s imports bring into scope.
    fn imports(&self, index: &Index<Self::Key>, file: &File<'_>) -> Self::Imports;

    /// The project's symbol `import` of `file` refers to, if it's one: a module.
    fn imported(&self, file: &File<'_>, import: &Import, units: &[SymbolIx]) -> Option<SymbolIx> {
        let _ = (file, import, units);
        None
    }

    /// The path an alias the file's imports bind as `first` stands for.
    fn alias<'i>(&self, imports: &'i Self::Imports, first: &str) -> Option<&'i [String]> {
        let _ = (imports, first);
        None
    }

    /// What `named`'s first names name outside the types it's written in.
    fn top(
        &self,
        index: &Index<Self::Key>,
        here: &Here<'_>,
        imports: &Self::Imports,
        named: Named<'_>,
    ) -> Option<Start>;
}

/// Adds `units` and `files` to `graph`, with every reference their names resolve to: what
/// it found, if `replay` keeps it.
pub fn resolve<S: Scopes>(
    graph: &mut Graph,
    units: &[Unit],
    files: &[File<'_>],
    replay: Replay<'_>,
) -> Option<Resolutions> {
    let first = graph.len();
    let mut index = make_room(graph, units, files);
    let unit_symbols: Vec<SymbolIx> = units
        .iter()
        .map(|unit| {
            graph.add(NewSymbol {
                id: unit.id.as_str().into(),
                kind: SymbolKind::Namespace(S::UNIT),
                name: unit.name.clone(),
                parent: None,
                location: None,
            })
        })
        .collect();
    let mut scopes = S::new(units);
    let prepared: Vec<Prepared> = files.par_iter().map(Prepared::of).collect();
    let placed: Vec<Placed> = files
        .iter()
        .zip(prepared)
        .map(|(file, prepared)| {
            let unit = unit_symbols[file.unit];
            place(graph, &mut index, &mut scopes, file, unit, prepared)
        })
        .collect();
    let Replay::From(last) = replay else {
        let mut resolver = Resolver {
            graph,
            index: &index,
            scopes: &scopes,
            unit_symbols: &unit_symbols,
            layout: None,
            recording: None,
        };
        for (file, placed) in files.iter().zip(&placed) {
            resolver.file(file, placed);
        }
        free_later(index, scopes, placed);
        return None;
    };
    let layout = Layout::new(first, &unit_symbols, files, &placed);
    let mut resolver = Resolver {
        graph,
        index: &index,
        scopes: &scopes,
        unit_symbols: &unit_symbols,
        layout: Some(&layout),
        recording: None,
    };
    let mut leaving = Leaving::new(Plan::new(units, files, last, S::FILES_ARE_MODULES));
    for (at, (file, placed)) in files.iter().zip(&placed).enumerate() {
        if let Some(entry) = leaving.plan().entry(at, file) {
            let replayed = replay::replay(resolver.graph, &layout, leaving.plan(), at, entry);
            match replayed {
                Some(Replayed::Same) => {
                    leaving.replayed(at, file, Arc::clone(entry));
                    continue;
                }
                Some(Replayed::Moved(entry)) => {
                    leaving.replayed(at, file, Arc::new(entry));
                    continue;
                }
                None => {}
            }
        }
        resolver.recording = Some(Recording::of(at));
        resolver.file(file, placed);
        if let Some(recording) = resolver.recording.take() {
            leaving.resolved(at, file, recording);
        }
    }
    let resolutions = leaving.finish();
    free_later(index, scopes, placed);
    Some(resolutions)
}

/// Makes room in `graph` for `units`, `files` and their declarations, and an index with
/// room for their families: a file is one when it's a module (Python), and a type always
/// is one. Placing them then doesn't grow the tables one doubling at a time.
fn make_room<K: Eq + Hash>(graph: &mut Graph, units: &[Unit], files: &[File<'_>]) -> Index<K> {
    let decls = files.iter().flat_map(|file| &file.summary.decls);
    let (count, types) = decls.fold((0, 0), |(count, types), decl| {
        (count + 1, types + usize::from(decl.kind.is_type()))
    });
    graph.reserve(units.len() + files.len() + count);
    Index::with_capacity(files.len() + types)
}

/// Frees what resolving built on the side on another thread: nothing waits for a large
/// project's index and scopes to be freed, one allocation at a time.
fn free_later<S: Scopes>(index: Index<S::Key>, scopes: S, placed: Vec<Placed>) {
    #[cfg(not(target_family = "wasm"))]
    std::thread::spawn(move || drop((index, scopes, placed)));
    #[cfg(target_family = "wasm")]
    drop((index, scopes, placed));
}

/// A file's symbols in the graph.
struct Placed {
    file: SymbolIx,
    /// Its path, shared by every reference written in it.
    path: Arc<str>,
    decls: Vec<SymbolIx>,
    /// Each declaration's family, if it's a type's.
    families: Vec<Option<FamilyIx>>,
}

/// Adds the file and its declarations to the graph, and to the index.
/// What placing a file's declarations takes of the file alone: their ids and names, made
/// for every file at once, before the files are placed in order.
struct Prepared {
    ids: Vec<Arc<str>>,
    names: Vec<String>,
}

impl Prepared {
    fn of(file: &File<'_>) -> Self {
        let decls = &file.summary.decls;
        Self {
            ids: ids::decls(file.name, decls),
            names: decls.iter().map(|decl| decl.name.clone()).collect(),
        }
    }
}

fn place<S: Scopes>(
    graph: &mut Graph,
    index: &mut Index<S::Key>,
    scopes: &mut S,
    file: &File<'_>,
    unit: SymbolIx,
    prepared: Prepared,
) -> Placed {
    let path: Arc<str> = file.name.into();
    let symbol = graph.add(NewSymbol {
        id: Arc::clone(&path),
        kind: SymbolKind::Namespace(S::FILE),
        name: base_name(file.name).to_owned(),
        parent: Some(unit),
        location: Some(Location {
            file: Arc::clone(&path),
            line: 1,
        }),
    });
    scopes.file(index, file, symbol);
    let summary = file.summary;
    let count = summary.decls.len();
    let mut decls: Vec<SymbolIx> = Vec::with_capacity(count);
    let mut keys: Vec<Option<S::Key>> = Vec::with_capacity(count);
    let mut families: Vec<Option<FamilyIx>> = Vec::with_capacity(count);
    let named = prepared.ids.into_iter().zip(prepared.names);
    for (decl, (id, name)) in summary.decls.iter().zip(named) {
        let parent = decl.parent.map_or(symbol, |parent| decls[parent as usize]);
        let ix = graph.add(NewSymbol {
            id,
            kind: SymbolKind::Other(decl.kind.as_str()),
            name,
            parent: Some(parent),
            location: Some(Location {
                file: Arc::clone(&path),
                line: decl.line,
            }),
        });
        decls.push(ix);
        let key = decl.kind.is_type().then(|| {
            let outer = decl
                .parent
                .and_then(|parent| keys[parent as usize].as_ref());
            scopes.key(file, decl, outer)
        });
        let family = key.clone().map(|key| index.family(key));
        if let Some(family) = family {
            let part = if decl.kind == DeclKind::Extension {
                Part::Extension
            } else {
                Part::Primary
            };
            index.declare(family, ix, part);
        }
        match decl.parent {
            Some(parent) => {
                if let Some(outer) = families[parent as usize] {
                    index.add_member(outer, &decl.name, ix);
                }
            }
            None => scopes.top_level(index, file, decl, family, ix),
        }
        if decl.kind == DeclKind::Method {
            match index.methods.get_mut(decl.name.as_str()) {
                Some(methods) => methods.push(ix),
                None => {
                    index.methods.insert(decl.name.clone(), vec![ix]);
                }
            }
        }
        keys.push(key);
        families.push(family);
    }
    Placed {
        file: symbol,
        path,
        decls,
        families,
    }
}

struct Resolver<'g, 'i, S: Scopes> {
    graph: &'g mut Graph,
    index: &'i Index<S::Key>,
    scopes: &'i S,
    unit_symbols: &'i [SymbolIx],
    /// Where the language's symbols are, if what's resolved is recorded.
    layout: Option<&'i Layout<'i>>,
    /// What resolving the file is recording for the next check, if it keeps it.
    recording: Option<Recording>,
}

enum Resolved {
    Symbol(SymbolIx),
    /// A method of a value, by its name, and the project's value it's called on, if it's
    /// one (`Config.shared` in `Config.shared.log()`).
    Method {
        on: Option<SymbolIx>,
        name: String,
    },
    /// A member of a type the project only extends: outside it.
    Elsewhere,
}

impl<S: Scopes> Resolver<'_, '_, S> {
    fn file(&mut self, file: &File<'_>, placed: &Placed) {
        let path = &placed.path;
        let scope = |decl: Option<u32>| decl.map_or(placed.file, |d| placed.decls[d as usize]);
        let imports = self.scopes.imports(self.index, file);
        for import in &file.summary.imports {
            if let Some(to) = self.scopes.imported(file, import, self.unit_symbols) {
                self.placed_ref(placed.file, to, RefKind::Use, path, import.line);
            }
        }
        for name in &file.summary.refs {
            let from = scope(name.scope);
            let kind = ref_kind(name.kind);
            // `using Models = App.Models;` makes `Models.User` `App.Models.User`, and
            // `import numpy as np` makes `np.array` `numpy.array`.
            let aliased = self.scopes.alias(&imports, &name.path[0]).map(|target| {
                let mut path = target.to_vec();
                path.extend(name.path[1..].iter().cloned());
                path
            });
            let named = aliased
                .as_deref()
                .map_or(Named::Written(&name.path), Named::Aliased);
            let written = named.path();
            let resolved = self.resolve(file, placed, &imports, name, named);
            match resolved {
                Some(Resolved::Symbol(to)) => self.placed_ref(from, to, kind, path, name.line),
                Some(Resolved::Method { on, name: method }) => {
                    if let Some(on) = on {
                        self.placed_ref(from, on, RefKind::Value, path, name.line);
                    }
                    self.methods(from, &method, path, name.line);
                }
                None | Some(Resolved::Elsewhere) if name.unknown == Unknown::Outside => {
                    self.external_ref(from, written, kind, path, name.line);
                }
                None | Some(Resolved::Elsewhere) => {
                    if name.kind == NameUse::Call
                        && let [_, .., last] = written
                    {
                        self.methods(from, last, path, name.line);
                    }
                }
            }
        }
        for call in &file.summary.calls {
            self.methods(scope(call.scope), &call.name, path, call.line);
        }
    }

    /// A reference from `from` to the project's `to`, at `line` of the file at `path`.
    fn placed_ref(
        &mut self,
        from: SymbolIx,
        to: SymbolIx,
        kind: RefKind,
        path: &Arc<str>,
        line: u32,
    ) {
        if let (Some(recording), Some(layout)) = (&mut self.recording, self.layout) {
            recording.placed(layout, from, to, kind, line);
        }
        self.graph.add_ref(Reference {
            from,
            to,
            kind,
            site: Location {
                file: Arc::clone(path),
                line,
            },
        });
    }

    /// A reference from `from` to what `written` names outside the project.
    fn external_ref(
        &mut self,
        from: SymbolIx,
        written: &[String],
        kind: RefKind,
        path: &Arc<str>,
        line: u32,
    ) {
        if let (Some(recording), Some(layout)) = (&mut self.recording, self.layout) {
            recording.external(layout, from, written, kind, line);
        }
        let to = self.graph.external_in(written, ".");
        self.graph.add_ref(Reference {
            from,
            to,
            kind,
            site: Location {
                file: Arc::clone(path),
                line,
            },
        });
    }

    /// A `method` reference from `from` to each method named `name`, unless more than
    /// [`MAX_METHOD_CANDIDATES`] are.
    fn methods(&mut self, from: SymbolIx, name: &str, path: &Arc<str>, line: u32) {
        let Some(methods) = self.index.methods.get(name) else {
            return;
        };
        if methods.len() > MAX_METHOD_CANDIDATES {
            return;
        }
        for &to in methods {
            self.placed_ref(from, to, RefKind::Method, path, line);
        }
    }

    /// What `name`, which stands for `named`, resolves to.
    fn resolve(
        &self,
        file: &File<'_>,
        placed: &Placed,
        imports: &S::Imports,
        name: &NameRef,
        named: Named<'_>,
    ) -> Option<Resolved> {
        let path = named.path();
        let here = Here {
            file,
            scope: name.scope,
            decls: &placed.decls,
            families: &placed.families,
            symbol: placed.file,
        };
        let enclosing = if S::MEMBERS_IN_SCOPE {
            self.enclosing(file, placed, name.scope, &path[0])
        } else {
            None
        };
        let start = enclosing.or_else(|| self.scopes.top(self.index, &here, imports, named))?;
        Some(self.members(start, name.kind, path))
    }

    /// `first` among the members of the declarations `scope` is in.
    fn enclosing(
        &self,
        file: &File<'_>,
        placed: &Placed,
        scope: Option<u32>,
        first: &str,
    ) -> Option<Start> {
        let mut scope = scope;
        while let Some(decl) = scope {
            if let Some(family) = placed.families[decl as usize]
                && let Some(member) = self.index.member(family, first)
            {
                return Some(Start::Symbol {
                    symbol: member,
                    at: 1,
                });
            }
            scope = file.summary.decls[decl as usize].parent;
        }
        None
    }

    /// What the rest of `path` names among the members of what its first names resolve
    /// to: the deepest it can, or a method of a value it names.
    fn members(&self, start: Start, kind: NameUse, path: &[String]) -> Resolved {
        let (mut family, mut symbol, at) = match start {
            Start::Symbol { symbol, at } => (self.index.family_of(symbol), Some(symbol), at),
            Start::Family { family, at } => (Some(family), None, at),
        };
        for (n, segment) in path.iter().enumerate().skip(at) {
            if let Some(member) = family.and_then(|family| self.index.member(family, segment)) {
                symbol = Some(member);
                family = self.index.family_of(member);
                continue;
            }
            // A member of a value, or of a type the project only extends: called, it's a
            // method of its name; else it's the deepest name resolved.
            let last = n + 1 == path.len();
            if kind == NameUse::Call && last && (family.is_none() || symbol.is_none()) {
                return Resolved::Method {
                    on: symbol,
                    name: segment.clone(),
                };
            }
            break;
        }
        symbol.map_or(Resolved::Elsewhere, Resolved::Symbol)
    }
}

const fn ref_kind(kind: NameUse) -> RefKind {
    match kind {
        NameUse::Type => RefKind::Type,
        NameUse::Call => RefKind::Call,
        NameUse::Value => RefKind::Value,
        NameUse::Inherit => RefKind::Impl,
    }
}

/// How many leading bytes `a` and `b` share.
#[must_use]
pub fn common_prefix(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()
}
