//! The graph of a project's Swift and C#: each unit, file and declaration as a symbol,
//! and what each name written resolves to.
//!
//! A name is looked up as each language does, closely enough to name what a reader
//! would: first among the members of the types it's written in (with those an extension
//! or another `partial` part declares), then
//! - in Swift, among its module's top-level declarations, then those of the project's
//!   modules its file imports (a name may be qualified by its module, `App.User`);
//! - in C#, in its namespace and those enclosing it, then those its file's `using`s
//!   name (an alias is its target, a `using static` type's members are in scope).
//!
//! The rest of a path is the members of what its first names resolve to. A name that
//! isn't the project's is outside it, by the path written (`Date.now`,
//! `Console.WriteLine`); a method called on a value is resolved by its name only (a
//! `method` reference to each method of that name), as Rust's are.

use std::sync::Arc;

use anvil_graph::{Graph, Location, NewSymbol, RefKind, Reference, SymbolIx, SymbolKind};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::Language;
use crate::ids::{self, base_name};
use crate::layout::Unit;
use crate::summary::{DeclKind, FileSummary, NameRef, NameUse, Unknown};

/// More methods of a name than this and a call of it is too ambiguous to be an edge
/// (`Dispose`, `ToString`), as in Rust.
const MAX_METHOD_CANDIDATES: usize = 8;

/// A file to resolve.
pub struct File<'a> {
    pub name: &'a str,
    pub language: Language,
    pub unit: usize,
    pub summary: &'a FileSummary,
}

/// A type's index in [`Index::families`].
type FamilyIx = usize;

/// What a type is in the project: its declarations (an extension, or each `partial`
/// part, is one) and their members by name.
#[derive(Default)]
struct Family {
    /// The one that isn't an extension, if the project declares it.
    primary: Option<SymbolIx>,
    members: FxHashMap<String, Vec<SymbolIx>>,
}

/// What makes two declarations parts of one type: in Swift, its name in its module; in
/// C#, its full name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum FamilyKey {
    Swift { unit: usize, name: String },
    CSharp { name: String },
}

/// What resolving looks names up in.
#[derive(Default)]
struct Index {
    families: Vec<Family>,
    by_key: FxHashMap<FamilyKey, FamilyIx>,
    /// Each type declaration's family.
    family_of: FxHashMap<SymbolIx, FamilyIx>,
    /// Each Swift module's top-level types, by name.
    swift_types: FxHashMap<usize, FxHashMap<String, FamilyIx>>,
    /// Each Swift module's top-level declarations that aren't types, by name.
    swift_top: FxHashMap<usize, FxHashMap<String, Vec<SymbolIx>>>,
    /// The project's Swift modules, by name: an import names one.
    swift_modules: FxHashMap<String, Vec<usize>>,
    /// Each C# namespace's types outside any, by name (`""` is the global namespace).
    csharp_types: FxHashMap<String, FxHashMap<String, FamilyIx>>,
    /// The namespaces in each C# namespace a type is declared in, or that enclose one:
    /// `App` has `Models` if `App.Models` is one.
    namespaces: FxHashMap<String, FxHashSet<String>>,
    /// Every method, by name, of each language.
    methods: FxHashMap<Language, FxHashMap<String, Vec<SymbolIx>>>,
}

impl Index {
    fn family(&mut self, key: FamilyKey) -> FamilyIx {
        if let Some(&ix) = self.by_key.get(&key) {
            return ix;
        }
        self.families.push(Family::default());
        let ix = self.families.len() - 1;
        self.by_key.insert(key, ix);
        ix
    }

    /// The member `name` of the type `family`.
    fn member(&self, family: FamilyIx, name: &str) -> Option<SymbolIx> {
        self.families[family].members.get(name)?.first().copied()
    }

    /// The type, or the family the project only extends, named `name` in `found`.
    fn start(&self, found: Option<&FamilyIx>, at: usize) -> Option<Start> {
        let &family = found?;
        Some(match self.families[family].primary {
            Some(symbol) => Start::Symbol { symbol, at },
            None => Start::Family { family, at },
        })
    }
}

/// Adds `units` and `files` to `graph`, with every reference their names resolve to.
pub fn resolve(graph: &mut Graph, units: &[Unit], files: &[File<'_>]) {
    let unit_symbols: Vec<SymbolIx> = units
        .iter()
        .map(|unit| {
            graph.add(NewSymbol {
                id: unit.id.clone(),
                kind: SymbolKind::Namespace(match unit.language {
                    Language::Swift => "module",
                    Language::CSharp => "project",
                }),
                name: unit.name.clone(),
                parent: None,
                location: None,
            })
        })
        .collect();
    let mut index = Index::default();
    for (ix, unit) in units.iter().enumerate() {
        if unit.language == Language::Swift {
            index
                .swift_modules
                .entry(unit.name.clone())
                .or_default()
                .push(ix);
        }
    }
    let placed: Vec<Placed> = files
        .iter()
        .map(|file| place(graph, &mut index, file, unit_symbols[file.unit]))
        .collect();
    let mut resolver = Resolver {
        graph,
        index: &index,
        units,
        unit_symbols: &unit_symbols,
    };
    for (file, placed) in files.iter().zip(&placed) {
        resolver.file(file, placed);
    }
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
fn place(graph: &mut Graph, index: &mut Index, file: &File<'_>, unit: SymbolIx) -> Placed {
    let path: Arc<str> = file.name.into();
    let symbol = graph.add(NewSymbol {
        id: file.name.to_owned(),
        kind: SymbolKind::Namespace("file"),
        name: base_name(file.name).to_owned(),
        parent: Some(unit),
        location: Some(Location {
            file: Arc::clone(&path),
            line: 1,
        }),
    });
    let summary = file.summary;
    let ids = ids::decls(file.name, &summary.decls);
    let mut decls: Vec<SymbolIx> = Vec::with_capacity(ids.len());
    let mut keys: Vec<Option<FamilyKey>> = Vec::with_capacity(ids.len());
    let mut families: Vec<Option<FamilyIx>> = Vec::with_capacity(ids.len());
    for (decl, id) in summary.decls.iter().zip(ids) {
        let parent = decl.parent.map_or(symbol, |parent| decls[parent as usize]);
        let ix = graph.add(NewSymbol {
            id,
            kind: SymbolKind::Other(decl.kind.as_str()),
            name: decl.name.clone(),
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
            family_key(file, decl.namespace.as_deref(), outer, &decl.name)
        });
        let family = key.clone().map(|key| index.family(key));
        if let Some(family) = family {
            index.family_of.insert(ix, family);
            let entry = &mut index.families[family];
            if decl.kind != DeclKind::Extension && entry.primary.is_none() {
                entry.primary = Some(ix);
            }
        }
        match decl.parent {
            Some(parent) => {
                if let Some(outer) = families[parent as usize] {
                    let members = &mut index.families[outer].members;
                    members.entry(decl.name.clone()).or_default().push(ix);
                }
            }
            None => top_level(
                index,
                file,
                decl.namespace.as_deref(),
                &decl.name,
                family,
                ix,
            ),
        }
        if decl.kind == DeclKind::Method {
            let methods = index.methods.entry(file.language).or_default();
            methods.entry(decl.name.clone()).or_default().push(ix);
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

/// Indexes a declaration outside any type: a type (`family`) by its name in its module
/// or namespace, anything else in Swift by its name in its module.
fn top_level(
    index: &mut Index,
    file: &File<'_>,
    namespace: Option<&str>,
    name: &str,
    family: Option<FamilyIx>,
    ix: SymbolIx,
) {
    match (file.language, family) {
        (Language::Swift, Some(family)) => {
            let types = index.swift_types.entry(file.unit).or_default();
            types.entry(name.to_owned()).or_insert(family);
        }
        (Language::Swift, None) => {
            let top = index.swift_top.entry(file.unit).or_default();
            top.entry(name.to_owned()).or_default().push(ix);
        }
        (Language::CSharp, Some(family)) => {
            let namespace = namespace.unwrap_or_default();
            let mut inner = namespace;
            while !inner.is_empty() {
                let (outer, last) = inner.rsplit_once('.').unwrap_or(("", inner));
                let children = index.namespaces.entry(outer.to_owned()).or_default();
                children.insert(last.to_owned());
                inner = outer;
            }
            let types = index.csharp_types.entry(namespace.to_owned()).or_default();
            types.entry(name.to_owned()).or_insert(family);
        }
        (Language::CSharp, None) => {}
    }
}

/// The family of a type named `name`: in Swift, its module's; in C#, its full name's.
fn family_key(
    file: &File<'_>,
    namespace: Option<&str>,
    outer: Option<&FamilyKey>,
    name: &str,
) -> FamilyKey {
    match (file.language, outer) {
        (Language::Swift, Some(FamilyKey::Swift { unit, name: outer })) => FamilyKey::Swift {
            unit: *unit,
            name: format!("{outer}.{name}"),
        },
        (Language::Swift, _) => FamilyKey::Swift {
            unit: file.unit,
            name: name.to_owned(),
        },
        (Language::CSharp, Some(FamilyKey::CSharp { name: outer })) => FamilyKey::CSharp {
            name: format!("{outer}.{name}"),
        },
        (Language::CSharp, _) => FamilyKey::CSharp {
            name: namespace.map_or_else(|| name.to_owned(), |ns| format!("{ns}.{name}")),
        },
    }
}

struct Resolver<'g, 'i> {
    graph: &'g mut Graph,
    index: &'i Index,
    units: &'i [Unit],
    unit_symbols: &'i [SymbolIx],
}

/// What a path's first names resolve to.
enum Start {
    /// A declaration, after `at` of the path's names.
    Symbol { symbol: SymbolIx, at: usize },
    /// A type the project only extends: its members, after `at` names.
    Family { family: FamilyIx, at: usize },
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

impl Resolver<'_, '_> {
    fn file(&mut self, file: &File<'_>, placed: &Placed) {
        let site = |line: u32| Location {
            file: Arc::clone(&placed.path),
            line,
        };
        let scope = |decl: Option<u32>| decl.map_or(placed.file, |d| placed.decls[d as usize]);
        let imports = Imports::of(file, self.index);
        if file.language == Language::Swift {
            for import in &file.summary.imports {
                if let Some(to) = self.swift_unit(file, &import.path[0]) {
                    self.graph.add_ref(Reference {
                        from: placed.file,
                        to: self.unit_symbols[to],
                        kind: RefKind::Use,
                        site: site(import.line),
                    });
                }
            }
        }
        for name in &file.summary.refs {
            let from = scope(name.scope);
            let kind = ref_kind(name.kind);
            match self.resolve(file, placed, &imports, name) {
                Some(Resolved::Symbol(to)) => self.graph.add_ref(Reference {
                    from,
                    to,
                    kind,
                    site: site(name.line),
                }),
                Some(Resolved::Method { on, name: method }) => {
                    if let Some(on) = on {
                        self.graph.add_ref(Reference {
                            from,
                            to: on,
                            kind: RefKind::Value,
                            site: site(name.line),
                        });
                    }
                    self.methods(file, from, &method, &site(name.line));
                }
                None | Some(Resolved::Elsewhere) if name.unknown == Unknown::Outside => {
                    let to = self.graph.external_in(&name.path, ".");
                    self.graph.add_ref(Reference {
                        from,
                        to,
                        kind,
                        site: site(name.line),
                    });
                }
                None | Some(Resolved::Elsewhere) => {
                    if name.kind == NameUse::Call
                        && let [_, .., last] = name.path.as_slice()
                    {
                        self.methods(file, from, last, &site(name.line));
                    }
                }
            }
        }
        for call in &file.summary.calls {
            self.methods(file, scope(call.scope), &call.name, &site(call.line));
        }
    }

    /// A `method` reference from `from` to each method named `name` of the file's
    /// language, unless more than [`MAX_METHOD_CANDIDATES`] are.
    fn methods(&mut self, file: &File<'_>, from: SymbolIx, name: &str, site: &Location) {
        let Some(methods) = self
            .index
            .methods
            .get(&file.language)
            .and_then(|methods| methods.get(name))
        else {
            return;
        };
        if methods.len() > MAX_METHOD_CANDIDATES {
            return;
        }
        for &to in methods {
            self.graph.add_ref(Reference {
                from,
                to,
                kind: RefKind::Method,
                site: site.clone(),
            });
        }
    }

    /// The project's Swift module named `name` an import in `file` names: the one
    /// nearest the file's own, if several are.
    fn swift_unit(&self, file: &File<'_>, name: &str) -> Option<usize> {
        let candidates = self.index.swift_modules.get(name)?;
        let own = &self.units[file.unit].id;
        candidates
            .iter()
            .copied()
            .max_by_key(|&ix| common_prefix(&self.units[ix].id, own))
    }

    fn resolve(
        &self,
        file: &File<'_>,
        placed: &Placed,
        imports: &Imports,
        name: &NameRef,
    ) -> Option<Resolved> {
        // `using Models = App.Models;` makes `Models.User` `App.Models.User`.
        let aliased = imports.aliases.get(&name.path[0]).map(|target| {
            let mut path = target.clone();
            path.extend(name.path[1..].iter().cloned());
            path
        });
        let path = aliased.as_deref().unwrap_or(&name.path);
        let start = self
            .enclosing(file, placed, name.scope, &path[0])
            .or_else(|| match file.language {
                Language::Swift => self.swift_top(file, imports, path),
                Language::CSharp if aliased.is_some() => self.qualified("", path),
                Language::CSharp => self.csharp_top(file, imports, name.scope, path),
            })?;
        Some(self.members(&start, name.kind, path))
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

    fn swift_top(&self, file: &File<'_>, imports: &Imports, path: &[String]) -> Option<Start> {
        let units = std::iter::once(file.unit).chain(imports.swift.iter().copied());
        for unit in units {
            if let Some(start) = self.in_swift_unit(unit, &path[0], 1) {
                return Some(start);
            }
        }
        // `App.User`: a name qualified by its module.
        let unit = self.swift_unit(file, &path[0])?;
        self.in_swift_unit(unit, path.get(1)?, 2)
    }

    fn in_swift_unit(&self, unit: usize, name: &str, at: usize) -> Option<Start> {
        let types = self.index.swift_types.get(&unit);
        if let Some(start) = self
            .index
            .start(types.and_then(|types| types.get(name)), at)
        {
            return Some(start);
        }
        let top = self.index.swift_top.get(&unit)?.get(name)?;
        Some(Start::Symbol {
            symbol: *top.first()?,
            at,
        })
    }

    fn csharp_top(
        &self,
        file: &File<'_>,
        imports: &Imports,
        scope: Option<u32>,
        path: &[String],
    ) -> Option<Start> {
        let namespace = scope
            .and_then(|decl| top_namespace(file.summary, decl))
            .or_else(|| file_namespace(file.summary))
            .unwrap_or_default();
        let mut enclosing = Some(namespace);
        while let Some(current) = enclosing {
            if let Some(start) = self.qualified(current, path) {
                return Some(start);
            }
            enclosing =
                (!current.is_empty()).then(|| current.rfind('.').map_or("", |dot| &current[..dot]));
        }
        for namespace in &imports.namespaces {
            if let Some(start) = self.qualified(namespace, path) {
                return Some(start);
            }
        }
        imports.statics.iter().find_map(|&family| {
            let member = self.index.member(family, &path[0])?;
            Some(Start::Symbol {
                symbol: member,
                at: 1,
            })
        })
    }

    /// The type `path`'s first names name in the namespace `namespace`: a type in it, or
    /// in a namespace in it (`Models.User` in `App`).
    fn qualified(&self, namespace: &str, path: &[String]) -> Option<Start> {
        let types = self.index.csharp_types.get(namespace);
        if let Some(start) = self
            .index
            .start(types.and_then(|types| types.get(&path[0])), 1)
        {
            return Some(start);
        }
        let is_namespace = |outer: &str, name: &str| {
            self.index
                .namespaces
                .get(outer)
                .is_some_and(|children| children.contains(name))
        };
        if path.len() < 2 || !is_namespace(namespace, &path[0]) {
            return None;
        }
        let mut inner = if namespace.is_empty() {
            path[0].clone()
        } else {
            format!("{namespace}.{}", path[0])
        };
        for (at, segment) in path.iter().enumerate().skip(1) {
            let types = self.index.csharp_types.get(&inner);
            if let Some(start) = self
                .index
                .start(types.and_then(|types| types.get(segment)), at + 1)
            {
                return Some(start);
            }
            if !is_namespace(&inner, segment) {
                return None;
            }
            inner.push('.');
            inner.push_str(segment);
        }
        None
    }

    /// What the rest of `path` names among the members of what its first names resolve
    /// to: the deepest it can, or a method of a value it names.
    fn members(&self, start: &Start, kind: NameUse, path: &[String]) -> Resolved {
        let (mut family, mut symbol, at) = match *start {
            Start::Symbol { symbol, at } => {
                (self.index.family_of.get(&symbol).copied(), Some(symbol), at)
            }
            Start::Family { family, at } => (Some(family), None, at),
        };
        for (n, segment) in path.iter().enumerate().skip(at) {
            if let Some(member) = family.and_then(|family| self.index.member(family, segment)) {
                symbol = Some(member);
                family = self.index.family_of.get(&member).copied();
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

/// What a file's imports bring into scope.
#[derive(Default)]
struct Imports {
    /// Swift: the project's modules imported.
    swift: Vec<usize>,
    /// C#: the namespaces `using`d.
    namespaces: Vec<String>,
    /// C#: `using Alias = Some.Path;`.
    aliases: FxHashMap<String, Vec<String>>,
    /// C#: the project's types a `using static` names.
    statics: Vec<FamilyIx>,
}

impl Imports {
    fn of(file: &File<'_>, index: &Index) -> Self {
        let mut imports = Self::default();
        for import in &file.summary.imports {
            match file.language {
                Language::Swift => {
                    if let Some(units) = index.swift_modules.get(&import.path[0]) {
                        imports.swift.extend(units);
                    }
                }
                Language::CSharp => {
                    let joined = import.path.join(".");
                    if let Some(alias) = &import.alias {
                        imports.aliases.insert(alias.clone(), import.path.clone());
                    } else if import.is_static {
                        let key = FamilyKey::CSharp { name: joined };
                        imports.statics.extend(index.by_key.get(&key));
                    } else {
                        imports.namespaces.push(joined);
                    }
                }
            }
        }
        imports
    }
}

/// The namespace of the type outside any that `decl` is in.
fn top_namespace(summary: &FileSummary, decl: u32) -> Option<&str> {
    let mut decl = decl;
    while let Some(parent) = summary.decls[decl as usize].parent {
        decl = parent;
    }
    summary.decls[decl as usize].namespace.as_deref()
}

/// A file's namespace, for code outside its types: its first type's.
fn file_namespace(summary: &FileSummary) -> Option<&str> {
    summary
        .decls
        .iter()
        .find_map(|decl| decl.namespace.as_deref())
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
fn common_prefix(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()
}
