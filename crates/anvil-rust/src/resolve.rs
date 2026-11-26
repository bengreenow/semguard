//! File summaries to a [`Graph`]: the module tree, every item a symbol, and every path
//! resolved through the module system (RFD0001, "Extracting Rust").
//!
//! Three phases, because an impl's id is made of what its self type and trait resolve to:
//!
//! 1. every item outside an impl becomes a symbol, module by module;
//! 2. every impl's header is resolved, and the impl and its items become symbols;
//! 3. every path, `use` and method call is resolved into a reference.

use std::cell::RefCell;
use std::sync::Arc;

use anvil_graph::{
    Atoms, FactSet, FactValue, Graph, Location, NewSymbol, RefKind, Reference, SymbolIx, SymbolKind,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::summary::{
    FileSummary, Forward, Function, Item, ItemIx, ItemKind, PathKind, RustPath, Scope, UseKind,
};

mod reuse;
use reuse::Recording;
pub use reuse::{Entry, Resolutions, interface};

/// A crate to assemble: its id, its root file, and the crates its code can name.
#[derive(Debug, Clone)]
pub struct CrateSpec {
    /// The symbol id: `anvil_graph` for a library, `bin:anvil` for anything else.
    pub id: String,
    /// The name code uses for it (`crate::` aside).
    pub name: String,
    pub package: String,
    pub target: &'static str,
    /// Extern crates by the name code uses: a workspace crate's index, or `None` for one
    /// outside the workspace.
    pub externs: FxHashMap<String, Option<usize>>,
}

/// A loaded file's index.
pub type FileIx = usize;

/// A loaded file: its name relative to the project root, and its summary.
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub name: Arc<str>,
    pub summary: Arc<FileSummary>,
    /// The digest of its content.
    pub digest: anvil_cache::Digest,
}

/// One file's place in one crate's module tree. The same file can be in several crates
/// (a `mod` declared by both `lib.rs` and `main.rs`): each is its own instance.
#[derive(Debug, Clone, Copy)]
pub struct Instance {
    pub file: FileIx,
    pub krate: usize,
    /// The `mod name;` item, in the instance that declares this file.
    pub declared_by: Option<(usize, ItemIx)>,
}

/// Every crate's module tree, as instances of loaded files.
#[derive(Debug, Default)]
pub struct Tree {
    pub files: Vec<LoadedFile>,
    pub crates: Vec<CrateSpec>,
    pub instances: Vec<Instance>,
    /// The file each `mod name;` item resolved to, by its declaring instance and item.
    pub children: FxHashMap<(usize, ItemIx), usize>,
    /// `mod name;` items whose file wasn't found or is excluded.
    pub missing: Vec<(usize, ItemIx)>,
}

/// The graph, and the facts only Rust has.
#[derive(Debug)]
pub struct Resolved {
    pub graph: Graph,
    pub facts: FactSet,
    pub method_calls: Vec<MethodCallSite>,
    /// What resolving each instance found, by its key: what the next run replays.
    pub resolutions: Resolutions,
    /// How many instances were replayed, not resolved.
    pub replayed: usize,
    pub stages: ResolveStages,
}

/// How long each phase of [`resolve`] took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResolveStages {
    /// Every item a symbol, and every impl's header resolved.
    pub symbols: std::time::Duration,
    /// Every path, `use` and method call, resolved or replayed.
    pub references: std::time::Duration,
    /// The `rust:*` facts.
    pub facts: std::time::Duration,
}

/// A method call, as `rust:method_call` has it and with its column: where a type checker's
/// index (SCIP) finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodCallSite {
    pub from: Arc<str>,
    pub name: String,
    pub file: Arc<str>,
    pub line: u32,
    /// In bytes from the line's start.
    pub column: u32,
}

/// What a path names: a project symbol, or a path outside the project.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Target {
    Symbol(SymbolIx),
    External(Vec<String>),
}

/// Which names a path may resolve to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Ns {
    Type,
    Value,
    Macro,
    Any,
}

impl Ns {
    fn admits(self, kind: SymbolKind) -> bool {
        use SymbolKind as K;
        match self {
            Self::Any => true,
            Self::Type => matches!(
                kind,
                K::Crate
                    | K::Module
                    | K::Struct
                    | K::Enum
                    | K::Union
                    | K::Trait
                    | K::Type
                    | K::Variant
            ),
            Self::Value => matches!(
                kind,
                K::Function | K::Const | K::Static | K::Struct | K::Variant
            ),
            Self::Macro => kind == K::Macro,
        }
    }
}

fn ns_of(kind: PathKind) -> Ns {
    match kind {
        PathKind::Call | PathKind::Value => Ns::Value,
        PathKind::Type | PathKind::Impl => Ns::Type,
        PathKind::Macro => Ns::Macro,
    }
}

fn ref_kind(kind: PathKind) -> RefKind {
    match kind {
        PathKind::Call => RefKind::Call,
        PathKind::Type => RefKind::Type,
        PathKind::Value => RefKind::Value,
        PathKind::Macro => RefKind::Macro,
        PathKind::Impl => RefKind::Impl,
    }
}

fn symbol_kind(kind: &ItemKind) -> SymbolKind {
    match kind {
        ItemKind::InlineModule | ItemKind::FileModule { .. } => SymbolKind::Module,
        ItemKind::Function => SymbolKind::Function,
        ItemKind::Struct => SymbolKind::Struct,
        ItemKind::Enum => SymbolKind::Enum,
        ItemKind::Variant => SymbolKind::Variant,
        ItemKind::Union => SymbolKind::Union,
        ItemKind::Trait => SymbolKind::Trait,
        ItemKind::Type => SymbolKind::Type,
        ItemKind::Const => SymbolKind::Const,
        ItemKind::Static => SymbolKind::Static,
        ItemKind::Macro => SymbolKind::Macro,
        ItemKind::Impl { .. } => SymbolKind::Impl,
    }
}

/// What a resolver knows of a project symbol besides the graph.
#[derive(Debug, Clone, Copy)]
struct Origin {
    krate: usize,
    instance: usize,
    item: Option<ItemIx>,
}

/// A `use` in the scope it's written in.
#[derive(Debug, Clone, Copy)]
struct UseAt {
    instance: usize,
    index: usize,
    scope: SymbolIx,
}

#[derive(Debug, Default)]
struct ScopeUses {
    named: FxHashMap<String, Vec<usize>>,
    globs: Vec<usize>,
}

/// One instance's items and uses, grouped by the scope they're written in.
#[derive(Debug, Default)]
struct ByScope {
    items: FxHashMap<Scope, Vec<ItemIx>>,
    uses: FxHashMap<Scope, Vec<usize>>,
}

/// What a method call may land on: functions in impls and traits by name, the symbols
/// only compiled for tests, and the crates each crate can reach.
struct Methods {
    by_name: FxHashMap<String, Vec<SymbolIx>>,
    test_only: FxHashSet<SymbolIx>,
    reachable: Vec<FxHashSet<usize>>,
}

impl Methods {
    /// Whether code at `from` can call `to`: only if `from`'s crate can reach `to`'s, and,
    /// if `to` is test code, only from test code of its own crate: neither another crate
    /// nor a build without `cfg(test)` has it.
    fn callable(&self, builder: &Builder<'_>, from: SymbolIx, to: SymbolIx) -> bool {
        let (from_crate, to_crate) = (builder.krate(from), builder.krate(to));
        self.reachable[from_crate].contains(&to_crate)
            && (!self.test_only.contains(&to)
                || (from_crate == to_crate && self.test_only.contains(&from)))
    }
}

struct Builder<'a> {
    tree: &'a Tree,
    /// The relations to write as facts.
    wanted: &'a crate::Wanted,
    by_scope: Vec<ByScope>,
    graph: Graph,
    crate_symbols: Vec<SymbolIx>,
    origins: FxHashMap<SymbolIx, Origin>,
    /// Each instance's symbol for each of its items, and for its own module.
    item_symbols: Vec<Vec<Option<SymbolIx>>>,
    instance_modules: Vec<Option<SymbolIx>>,
    /// Named children, by parent and name.
    members: FxHashMap<SymbolIx, FxHashMap<String, Vec<SymbolIx>>>,
    uses: Vec<UseAt>,
    scope_uses: FxHashMap<SymbolIx, ScopeUses>,
    /// What each impl's `Self` is, and each impl by the type it's for.
    self_types: FxHashMap<SymbolIx, Target>,
    impls_by_type: FxHashMap<Target, Vec<SymbolIx>>,
    trait_impls: Vec<(SymbolIx, Target, Target)>,
    inherent_impls: Vec<(SymbolIx, Target)>,
    macros_by_crate: FxHashMap<(usize, String), SymbolIx>,
    deferred: Vec<(usize, ItemIx, SymbolIx)>,
    memo: RefCell<FxHashMap<(usize, Ns), Option<Target>>>,
    method_calls: Vec<MethodCallSite>,
    in_progress: RefCell<FxHashSet<(usize, Ns)>>,
    facts: FactSet,
}

/// Builds the graph of `tree`, replaying what `previous` found of every instance whose
/// key it has.
#[must_use]
pub fn resolve(tree: &Tree, previous: &Resolutions, wanted: &crate::Wanted) -> Resolved {
    let started = std::time::Instant::now();
    let mut builder = Builder::new(tree, wanted);
    builder.create_crates();
    builder.create_impls();
    let symbols = started.elapsed();
    let started = std::time::Instant::now();
    builder.memo.borrow_mut().clear();
    let (resolutions, replayed) = builder.resolve_references(previous);
    let references = started.elapsed();
    let started = std::time::Instant::now();
    builder.item_facts();
    builder.body_facts();
    builder.syntax_facts();
    builder.impl_facts();
    builder.graph.dedup_refs();
    Resolved {
        graph: builder.graph,
        facts: builder.facts,
        method_calls: builder.method_calls,
        resolutions,
        replayed,
        stages: ResolveStages {
            symbols,
            references,
            facts: started.elapsed(),
        },
    }
}

impl<'a> Builder<'a> {
    fn new(tree: &'a Tree, wanted: &'a crate::Wanted) -> Self {
        let by_scope = tree
            .instances
            .iter()
            .map(|instance| {
                let summary = &tree.files[instance.file].summary;
                let mut by_scope = ByScope::default();
                for (ix, item) in summary.items.iter().enumerate() {
                    by_scope
                        .items
                        .entry(item.scope)
                        .or_default()
                        .push(ix_u32(ix));
                }
                for (ix, use_) in summary.uses.iter().enumerate() {
                    by_scope.uses.entry(use_.scope).or_default().push(ix);
                }
                by_scope
            })
            .collect();
        Self {
            tree,
            wanted,
            by_scope,
            graph: Graph::new(),
            crate_symbols: Vec::new(),
            origins: FxHashMap::default(),
            item_symbols: tree
                .instances
                .iter()
                .map(|instance| vec![None; tree.files[instance.file].summary.items.len()])
                .collect(),
            instance_modules: vec![None; tree.instances.len()],
            members: FxHashMap::default(),
            uses: Vec::new(),
            scope_uses: FxHashMap::default(),
            self_types: FxHashMap::default(),
            impls_by_type: FxHashMap::default(),
            trait_impls: Vec::new(),
            inherent_impls: Vec::new(),
            macros_by_crate: FxHashMap::default(),
            deferred: Vec::new(),
            memo: RefCell::default(),
            in_progress: RefCell::default(),
            facts: FactSet::new(),
            method_calls: Vec::new(),
        }
    }

    fn summary(&self, instance: usize) -> &'a FileSummary {
        &self.tree.files[self.tree.instances[instance].file].summary
    }

    fn file(&self, instance: usize) -> Arc<str> {
        Arc::clone(&self.tree.files[self.tree.instances[instance].file].name)
    }

    fn item(&self, instance: usize, ix: ItemIx) -> &'a Item {
        &self.summary(instance).items[ix as usize]
    }

    fn scope_symbol(&self, instance: usize, scope: Scope) -> Option<SymbolIx> {
        match scope {
            Scope::File => self.instance_modules[instance],
            Scope::Item(ix) => self.item_symbols[instance][ix as usize],
        }
    }

    fn krate(&self, symbol: SymbolIx) -> usize {
        if let Some(origin) = self.origins.get(&symbol) {
            return origin.krate;
        }
        self.origins[&self
            .graph
            .ancestors(symbol)
            .last()
            .expect("a symbol has a root")]
            .krate
    }

    fn add(&mut self, symbol: NewSymbol, origin: Origin) -> SymbolIx {
        let parent = symbol.parent;
        let name = symbol.name.clone();
        let ix = self.graph.add(symbol);
        self.origins.insert(ix, origin);
        if let Some(parent) = parent
            && !name.is_empty()
        {
            self.members
                .entry(parent)
                .or_default()
                .entry(name)
                .or_default()
                .push(ix);
        }
        ix
    }

    // Phase 1: crates, modules and items.

    fn create_crates(&mut self) {
        for (krate, spec) in self.tree.crates.iter().enumerate() {
            let root_instance = self
                .tree
                .instances
                .iter()
                .position(|instance| instance.krate == krate && instance.declared_by.is_none())
                .expect("every crate has a root instance");
            let symbol = self.add(
                NewSymbol {
                    id: spec.id.clone(),
                    kind: SymbolKind::Crate,
                    name: spec.name.clone(),
                    parent: None,
                    location: Some(Location {
                        file: self.file(root_instance),
                        line: 1,
                    }),
                },
                Origin {
                    krate,
                    instance: root_instance,
                    item: None,
                },
            );
            self.crate_symbols.push(symbol);
            // The graph tells apart crates of one id (two packages' `it` tests): the
            // facts name each as its symbol, so `within` joins them.
            let id = Arc::clone(&self.graph.symbol(symbol).id);
            self.facts.insert(
                "rust:crate",
                vec![
                    FactValue::Str(id),
                    spec.package.as_str().into(),
                    spec.target.into(),
                ],
            );
            self.enter_file(root_instance, symbol);
        }
    }

    /// `module` is the symbol of `instance`'s file.
    fn enter_file(&mut self, instance: usize, module: SymbolIx) {
        self.instance_modules[instance] = Some(module);
        self.register_uses(instance, Scope::File, module);
        self.create_items(instance, Scope::File, module);
    }

    fn register_uses(&mut self, instance: usize, scope: Scope, symbol: SymbolIx) {
        let Some(indexes) = self.by_scope[instance].uses.get(&scope) else {
            return;
        };
        for &index in indexes {
            let at = self.uses.len();
            self.uses.push(UseAt {
                instance,
                index,
                scope: symbol,
            });
            let kind = &self.summary(instance).uses[index].kind;
            let uses = self.scope_uses.entry(symbol).or_default();
            match kind {
                UseKind::Named { alias } => uses.named.entry(alias.clone()).or_default().push(at),
                UseKind::Glob => uses.globs.push(at),
            }
        }
    }

    fn create_items(&mut self, instance: usize, scope: Scope, parent: SymbolIx) {
        let Some(items) = self.by_scope[instance].items.get(&scope).cloned() else {
            return;
        };
        for ix in items {
            if matches!(self.item(instance, ix).kind, ItemKind::Impl { .. }) {
                self.deferred.push((instance, ix, parent));
            } else {
                let id = format!(
                    "{}::{}",
                    self.graph.symbol(parent).id,
                    self.item(instance, ix).name
                );
                self.create_item(instance, ix, parent, id);
            }
        }
    }

    fn create_item(
        &mut self,
        instance: usize,
        ix: ItemIx,
        parent: SymbolIx,
        id: String,
    ) -> SymbolIx {
        let item = self.item(instance, ix);
        let krate = self.tree.instances[instance].krate;
        // A module in a file of its own is defined there, not where `mod` declares it.
        let location = match self.tree.children.get(&(instance, ix)) {
            Some(&child) => Location {
                file: self.file(child),
                line: 1,
            },
            None => Location {
                file: self.file(instance),
                line: item.line,
            },
        };
        let symbol = self.add(
            NewSymbol {
                id,
                kind: symbol_kind(&item.kind),
                name: item.name.clone(),
                parent: Some(parent),
                location: Some(location),
            },
            Origin {
                krate,
                instance,
                item: Some(ix),
            },
        );
        self.item_symbols[instance][ix as usize] = Some(symbol);
        if item.kind == ItemKind::Macro {
            self.macros_by_crate
                .entry((krate, item.name.clone()))
                .or_insert(symbol);
        }
        self.register_uses(instance, Scope::Item(ix), symbol);
        match &item.kind {
            ItemKind::FileModule { .. } => {
                if let Some(&child) = self.tree.children.get(&(instance, ix)) {
                    self.enter_file(child, symbol);
                }
            }
            _ => self.create_items(instance, Scope::Item(ix), symbol),
        }
        symbol
    }

    // Phase 2: impls.

    fn create_impls(&mut self) {
        while let Some((instance, ix, parent)) = self.deferred.pop() {
            let ItemKind::Impl { self_type, trait_ } = &self.item(instance, ix).kind else {
                continue;
            };
            let resolve_header = |this: &Self, path: &RustPath| {
                this.resolve_path(parent, path, Ns::Type)
                    .unwrap_or_else(|| Target::External(path.segments.clone()))
            };
            let self_target = self_type.as_ref().map(|path| resolve_header(self, path));
            let trait_target = trait_.as_ref().map(|path| resolve_header(self, path));
            let type_id = self_target
                .as_ref()
                .map_or_else(|| "_".to_owned(), |target| self.target_id(target));
            let id = match &trait_target {
                Some(trait_target) => {
                    format!("impl {} for {type_id}", self.target_id(trait_target))
                }
                None => format!("impl {type_id}"),
            };
            let symbol = self.create_impl(instance, ix, parent, id);
            if let Some(self_target) = &self_target {
                self.self_types.insert(symbol, self_target.clone());
                self.impls_by_type
                    .entry(self_target.clone())
                    .or_default()
                    .push(symbol);
            }
            match (self_target, trait_target) {
                (Some(ty), Some(tr)) => self.trait_impls.push((symbol, ty, tr)),
                (Some(ty), None) => self.inherent_impls.push((symbol, ty)),
                _ => {}
            }
        }
        // Inherent impls first, so `Type::f` finds an inherent `f` before a trait's.
        let inherent: FxHashSet<SymbolIx> = self
            .inherent_impls
            .iter()
            .map(|(impl_, _)| *impl_)
            .collect();
        for impls in self.impls_by_type.values_mut() {
            impls.sort_by_key(|impl_| (!inherent.contains(impl_), *impl_));
        }
    }

    fn create_impl(
        &mut self,
        instance: usize,
        ix: ItemIx,
        parent: SymbolIx,
        id: String,
    ) -> SymbolIx {
        let item = self.item(instance, ix);
        let krate = self.tree.instances[instance].krate;
        let symbol = self.add(
            NewSymbol {
                id,
                kind: SymbolKind::Impl,
                name: String::new(),
                parent: Some(parent),
                location: Some(Location {
                    file: self.file(instance),
                    line: item.line,
                }),
            },
            Origin {
                krate,
                instance,
                item: Some(ix),
            },
        );
        self.item_symbols[instance][ix as usize] = Some(symbol);
        self.register_uses(instance, Scope::Item(ix), symbol);
        // An impl's items are named after what it's for, not where it's written.
        let prefix = self.impl_item_prefix(instance, ix, symbol);
        if let Some(items) = self.by_scope[instance].items.get(&Scope::Item(ix)).cloned() {
            for child in items {
                let id = format!("{prefix}::{}", self.item(instance, child).name);
                self.create_item(instance, child, symbol, id);
            }
        }
        symbol
    }

    /// `Type` for an inherent impl's items, `<Type as Trait>` for a trait impl's.
    fn impl_item_prefix(&self, instance: usize, ix: ItemIx, impl_symbol: SymbolIx) -> String {
        let ItemKind::Impl { self_type, trait_ } = &self.item(instance, ix).kind else {
            unreachable!()
        };
        let parent = self
            .graph
            .symbol(impl_symbol)
            .parent
            .expect("an impl has a parent");
        let id_of = |path: &RustPath| {
            self.resolve_path(parent, path, Ns::Type).map_or_else(
                || path.segments.join("::"),
                |target| self.target_id(&target),
            )
        };
        let type_id = self_type.as_ref().map_or_else(|| "_".to_owned(), id_of);
        match trait_ {
            Some(trait_) => format!("<{type_id} as {}>", id_of(trait_)),
            None => type_id,
        }
    }

    fn target_id(&self, target: &Target) -> String {
        match target {
            Target::Symbol(symbol) => self.graph.symbol(*symbol).id.to_string(),
            Target::External(path) => path.join("::"),
        }
    }

    // Name resolution.

    fn resolve_path(&self, site: SymbolIx, path: &RustPath, ns: Ns) -> Option<Target> {
        let (first, rest) = path.segments.split_first()?;
        let first_ns = if rest.is_empty() { ns } else { Ns::Type };
        let mut target = if path.global {
            self.extern_crate(site, first)?
        } else {
            match first.as_str() {
                "crate" | "$crate" => Target::Symbol(self.crate_symbols[self.krate(site)]),
                "self" => Target::Symbol(self.module_at(site)),
                "super" => Target::Symbol(self.graph.module_of(self.module_at(site))?),
                "Self" => self.self_type(site)?,
                name => self.lookup_first(site, name, first_ns)?,
            }
        };
        for (i, segment) in rest.iter().enumerate() {
            let last = i + 1 == rest.len();
            let segment_ns = if last { ns } else { Ns::Type };
            target = match (target, segment.as_str()) {
                (Target::Symbol(module), "super") if self.graph.symbol(module).kind.is_module() => {
                    Target::Symbol(self.graph.module_of(module)?)
                }
                (Target::Symbol(ty), segment) if last && self.is_type(ty) => {
                    // An item a derive or a blanket impl gives the type is not seen; the
                    // dependency on the type is real, so the path names the type.
                    self.step(Target::Symbol(ty), segment, segment_ns)
                        .unwrap_or(Target::Symbol(ty))
                }
                (target, segment) => self.step(target, segment, segment_ns)?,
            };
        }
        Some(target)
    }

    fn is_type(&self, symbol: SymbolIx) -> bool {
        matches!(
            self.graph.symbol(symbol).kind,
            SymbolKind::Struct
                | SymbolKind::Enum
                | SymbolKind::Union
                | SymbolKind::Type
                | SymbolKind::Trait
        )
    }

    fn module_at(&self, site: SymbolIx) -> SymbolIx {
        if self.graph.symbol(site).kind.is_module() {
            site
        } else {
            self.graph
                .module_of(site)
                .expect("every project symbol is in a module")
        }
    }

    fn self_type(&self, site: SymbolIx) -> Option<Target> {
        self.graph
            .ancestors(site)
            .find_map(|ancestor| match self.graph.symbol(ancestor).kind {
                SymbolKind::Impl => self.self_types.get(&ancestor).cloned(),
                SymbolKind::Trait | SymbolKind::Struct | SymbolKind::Enum | SymbolKind::Union => {
                    Some(Target::Symbol(ancestor))
                }
                _ => None,
            })
    }

    /// A path's first segment: in the function bodies around `site`, then in its module,
    /// then among its crate's extern crates.
    fn lookup_first(&self, site: SymbolIx, name: &str, ns: Ns) -> Option<Target> {
        for scope in self.graph.ancestors(site) {
            let kind = self.graph.symbol(scope).kind;
            if kind.is_module() {
                return self
                    .lookup_in(scope, name, ns, &mut Vec::new())
                    .or_else(|| self.extern_crate(site, name))
                    .or_else(|| self.crate_macro(site, name, ns))
                    .or_else(|| prelude(name, ns));
            }
            if matches!(
                kind,
                SymbolKind::Function | SymbolKind::Const | SymbolKind::Static
            ) && let Some(found) = self.lookup_in(scope, name, ns, &mut Vec::new())
            {
                return Some(found);
            }
        }
        None
    }

    /// `name` in `scope`'s namespace: its items, then its named imports, then its globs.
    /// `visited` holds the scopes globs have led here through, so a cycle of globs ends; it
    /// stays empty, and unallocated, for a lookup no glob answers.
    fn lookup_in(
        &self,
        scope: SymbolIx,
        name: &str,
        ns: Ns,
        visited: &mut Vec<(SymbolIx, Ns)>,
    ) -> Option<Target> {
        if let Some(found) = self.member(scope, name, ns) {
            return Some(Target::Symbol(found));
        }
        let uses = self.scope_uses.get(&scope)?;
        for &at in uses.named.get(name).into_iter().flatten() {
            if let Some(found) = self.resolve_use(at, ns) {
                return Some(found);
            }
        }
        for &at in &uses.globs {
            match self.resolve_use(at, Ns::Type) {
                Some(Target::Symbol(holder)) => {
                    let kind = self.graph.symbol(holder).kind;
                    let found = if kind == SymbolKind::Enum {
                        self.member(holder, name, ns).map(Target::Symbol)
                    } else if kind.is_module() {
                        if visited.is_empty() {
                            visited.push((scope, ns));
                        }
                        if visited.contains(&(holder, ns)) {
                            continue;
                        }
                        visited.push((holder, ns));
                        self.lookup_in(holder, name, ns, visited)
                    } else {
                        None
                    };
                    if found.is_some() {
                        return found;
                    }
                }
                // What a glob brings in from outside the project is unknown.
                Some(Target::External(_)) | None => {}
            }
        }
        None
    }

    fn member(&self, scope: SymbolIx, name: &str, ns: Ns) -> Option<SymbolIx> {
        self.members
            .get(&scope)?
            .get(name)?
            .iter()
            .copied()
            .find(|&member| ns.admits(self.graph.symbol(member).kind))
    }

    /// What a `use` names, memoized. A `use` met again while it's being resolved names
    /// nothing, so `use foo;` can fall back to the extern crate `foo`.
    fn resolve_use(&self, at: usize, ns: Ns) -> Option<Target> {
        if let Some(found) = self.memo.borrow().get(&(at, ns)) {
            return found.clone();
        }
        if !self.in_progress.borrow_mut().insert((at, ns)) {
            return None;
        }
        let UseAt {
            instance,
            index,
            scope,
        } = self.uses[at];
        let use_ = &self.summary(instance).uses[index];
        let found = self.resolve_path(scope, &use_.path, ns);
        self.in_progress.borrow_mut().remove(&(at, ns));
        self.memo.borrow_mut().insert((at, ns), found.clone());
        found
    }

    fn extern_crate(&self, site: SymbolIx, name: &str) -> Option<Target> {
        let spec = &self.tree.crates[self.krate(site)];
        match spec.externs.get(name) {
            Some(Some(krate)) => Some(Target::Symbol(self.crate_symbols[*krate])),
            Some(None) => Some(Target::External(vec![name.to_owned()])),
            None if matches!(name, "std" | "core" | "alloc" | "proc_macro" | "test") => {
                Some(Target::External(vec![name.to_owned()]))
            }
            None => None,
        }
    }

    /// A `macro_rules!` anywhere in the crate: textual scoping is not followed.
    fn crate_macro(&self, site: SymbolIx, name: &str, ns: Ns) -> Option<Target> {
        if ns != Ns::Macro {
            return None;
        }
        self.macros_by_crate
            .get(&(self.krate(site), name.to_owned()))
            .map(|&m| Target::Symbol(m))
    }

    /// One more segment after `target`.
    fn step(&self, target: Target, segment: &str, ns: Ns) -> Option<Target> {
        let holder = match target {
            Target::External(mut path) => {
                path.push(segment.to_owned());
                return Some(Target::External(path));
            }
            Target::Symbol(holder) => holder,
        };
        match self.graph.symbol(holder).kind {
            kind if kind.is_module() => self.lookup_in(holder, segment, ns, &mut Vec::new()),
            SymbolKind::Trait => self.member(holder, segment, Ns::Any).map(Target::Symbol),
            SymbolKind::Enum => self
                .member(holder, segment, Ns::Any)
                .map(Target::Symbol)
                .or_else(|| self.associated(&Target::Symbol(holder), segment)),
            SymbolKind::Struct | SymbolKind::Union | SymbolKind::Type => {
                self.associated(&Target::Symbol(holder), segment)
            }
            _ => None,
        }
    }

    /// `Type::name`: an item of one of `Type`'s impls, inherent ones first.
    fn associated(&self, ty: &Target, name: &str) -> Option<Target> {
        self.impls_by_type
            .get(ty)?
            .iter()
            .find_map(|&impl_| self.member(impl_, name, Ns::Any))
            .map(Target::Symbol)
    }

    // Phase 3: references.

    /// Every instance's references: replayed from `previous` if it has the instance's
    /// key, else resolved. What each found, by key, and how many were replayed.
    fn resolve_references(&mut self, previous: &Resolutions) -> (Resolutions, usize) {
        let keys = self.keys();
        let mut uses: Vec<Vec<usize>> = vec![Vec::new(); self.tree.instances.len()];
        for (at, use_at) in self.uses.iter().enumerate() {
            uses[use_at.instance].push(at);
        }
        let mut methods = None;
        let mut resolutions = Resolutions::default();
        let mut replayed = 0;
        let mut names = Atoms::default();
        for (instance, key) in keys.into_iter().enumerate() {
            let file = self.file(instance);
            self.method_call_facts(instance, &file, &mut names);
            let entry = match previous.get(&key) {
                Some(entry) if self.replay(entry, &file) => {
                    replayed += 1;
                    entry.clone()
                }
                _ => {
                    let methods = methods.get_or_insert_with(|| self.method_candidates());
                    self.resolve_instance(instance, &uses[instance], methods, &file)
                }
            };
            resolutions.insert(key, entry);
        }
        let missing = if self.wanted.wants("rust:unresolved") {
            &self.tree.missing[..]
        } else {
            &[]
        };
        for (instance, ix) in missing {
            let Some(module) = self.item_symbols[*instance][*ix as usize] else {
                continue;
            };
            let item = self.item(*instance, *ix);
            self.facts.insert(
                "rust:unresolved",
                vec![
                    Arc::clone(&self.graph.symbol(module).id).into(),
                    format!("mod {}", item.name).as_str().into(),
                    self.file(*instance).into(),
                    item.line.into(),
                ],
            );
        }
        (resolutions, replayed)
    }

    /// `rust:method_call` for each method call of `instance`, and its site: they're what's
    /// written, so they need no resolving.
    fn method_call_facts(&mut self, instance: usize, file: &Arc<str>, names: &mut Atoms<'a>) {
        let wanted = self.wanted.wants("rust:method_call");
        let summary = self.summary(instance);
        for call in &summary.method_calls {
            let Some(site) = self.scope_symbol(instance, call.scope) else {
                continue;
            };
            let id = Arc::clone(&self.graph.symbol(site).id);
            if wanted {
                let row = vec![
                    Arc::clone(&id).into(),
                    names.get(&call.name),
                    Arc::clone(file).into(),
                    call.line.into(),
                ];
                self.facts.insert("rust:method_call", row);
            }
            self.method_calls.push(MethodCallSite {
                from: id,
                name: call.name.clone(),
                file: Arc::clone(file),
                line: call.line,
                column: call.column,
            });
        }
    }

    /// What a method call may land on: functions in impls and traits by name, and which of
    /// them each crate's code can call.
    fn method_candidates(&self) -> Methods {
        Methods {
            by_name: self.methods_by_name(),
            test_only: self.test_only(),
            reachable: self.reachable_crates(),
        }
    }

    /// Resolves `instance`'s paths, method calls and `uses` (indexes into `self.uses`),
    /// adding the references to the graph, and records them.
    fn resolve_instance(
        &mut self,
        instance: usize,
        uses: &[usize],
        methods: &Methods,
        file: &Arc<str>,
    ) -> Entry {
        let mut recording = Recording::default();
        let summary = self.summary(instance);
        for path in &summary.paths {
            let Some(site) = self.scope_symbol(instance, path.scope) else {
                continue;
            };
            let found = self.resolve_path(site, &path.path, ns_of(path.kind));
            let kind = ref_kind(path.kind);
            self.reference(
                &mut recording,
                site,
                found,
                kind,
                &path.path,
                file,
                path.line,
            );
        }
        for call in &summary.method_calls {
            let Some(site) = self.scope_symbol(instance, call.scope) else {
                continue;
            };
            let candidates: Vec<SymbolIx> = methods
                .by_name
                .get(call.name.as_str())
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .copied()
                .filter(|&to| methods.callable(self, site, to))
                .collect();
            if candidates.len() <= MAX_METHOD_CANDIDATES {
                for to in candidates {
                    let found = Some(Target::Symbol(to));
                    let path = RustPath::default();
                    self.reference(
                        &mut recording,
                        site,
                        found,
                        RefKind::Method,
                        &path,
                        file,
                        call.line,
                    );
                }
            }
        }
        for &at in uses {
            let UseAt { index, scope, .. } = self.uses[at];
            let written = &summary.uses[index];
            let ns = match written.kind {
                UseKind::Named { .. } => Ns::Any,
                UseKind::Glob => Ns::Type,
            };
            let found = self.resolve_path(scope, &written.path, ns);
            self.reference(
                &mut recording,
                scope,
                found,
                RefKind::Use,
                &written.path,
                file,
                written.line,
            );
        }
        recording.finish()
    }

    /// Adds a reference from `site` to what `path` resolved to, or that it didn't
    /// resolve, and records it.
    #[allow(clippy::too_many_arguments)]
    fn reference(
        &mut self,
        recording: &mut Recording,
        site: SymbolIx,
        found: Option<Target>,
        kind: RefKind,
        path: &RustPath,
        file: &Arc<str>,
        line: u32,
    ) {
        let Some(found) = found else {
            if path.segments.len() > 1 && !is_unknowable(path) {
                let written = path.display();
                self.record_unresolved(recording, site, &written, line);
                self.unresolved(site, &written, file, line);
            }
            return;
        };
        self.record_ref(recording, site, &found, kind, line);
        let to = match found {
            Target::Symbol(to) => to,
            Target::External(segments) => self.graph.external(&segments),
        };
        self.graph.add_ref(Reference {
            from: site,
            to,
            kind,
            site: Location {
                file: Arc::clone(file),
                line,
            },
        });
    }

    /// `rust:unresolved` for a path written at `site` that names nothing known.
    fn unresolved(&mut self, site: SymbolIx, written: &str, file: &Arc<str>, line: u32) {
        if !self.wanted.wants("rust:unresolved") {
            return;
        }
        self.facts.insert(
            "rust:unresolved",
            vec![
                Arc::clone(&self.graph.symbol(site).id).into(),
                written.into(),
                Arc::clone(file).into(),
                line.into(),
            ],
        );
    }

    /// Functions in impls and traits, by name: the candidates for a method call.
    fn methods_by_name(&self) -> FxHashMap<String, Vec<SymbolIx>> {
        let mut methods: FxHashMap<String, Vec<SymbolIx>> = FxHashMap::default();
        for (ix, symbol) in self.graph.symbols() {
            let in_impl_or_trait = symbol.parent.is_some_and(|parent| {
                matches!(
                    self.graph.symbol(parent).kind,
                    SymbolKind::Impl | SymbolKind::Trait
                )
            });
            if symbol.kind == SymbolKind::Function && in_impl_or_trait {
                methods.entry(symbol.name.clone()).or_default().push(ix);
            }
        }
        methods
    }

    /// How code is written (`rust:syntax`), and, if they're wanted, the comments.
    fn syntax_facts(&mut self) {
        let syntax = self.wanted.wants("rust:syntax");
        let comments = self.wanted.any(crate::COMMENTS);
        if !syntax && !comments {
            return;
        }
        let mut atoms = Atoms::default();
        for instance in 0..self.tree.instances.len() {
            let summary = self.summary(instance);
            let file = self.file(instance);
            let sites = if syntax { &summary.syntax[..] } else { &[] };
            for site in sites {
                let Some(symbol) = self.scope_symbol(instance, site.scope) else {
                    continue;
                };
                self.facts.insert(
                    "rust:syntax",
                    vec![
                        Arc::clone(&self.graph.symbol(symbol).id).into(),
                        site.kind.as_str().into(),
                        Arc::clone(&file).into(),
                        site.line.into(),
                    ],
                );
            }
            if comments {
                comment_facts(&mut self.facts, &mut atoms, &file, &summary.comments);
            }
        }
    }

    /// What functions, fields and literals are: sizes, signatures, bodies' shapes, and what
    /// a function passes its parameters on to.
    fn body_facts(&mut self) {
        let functions = self.wanted.any(&FUNCTION_RELATIONS);
        let fields = self.wanted.wants("rust:field");
        let literals = self.wanted.wants("rust:literal");
        let mut atoms = Atoms::default();
        for instance in 0..self.tree.instances.len() {
            let summary = self.summary(instance);
            for function in &summary.functions {
                if let Some(symbol) = self.item_symbols[instance][function.item as usize] {
                    if functions {
                        self.function_facts(symbol, function, &mut atoms);
                    } else {
                        self.forwards(symbol, function);
                    }
                }
            }
            let fields = if fields { &summary.fields[..] } else { &[] };
            for field in fields {
                let Some(symbol) = self.item_symbols[instance][field.item as usize] else {
                    continue;
                };
                self.facts.insert(
                    "rust:field",
                    vec![
                        Arc::clone(&self.graph.symbol(symbol).id).into(),
                        field.index.into(),
                        atoms.get(&field.name),
                        atoms.get(&field.ty),
                    ],
                );
            }
            let file = self.file(instance);
            let literals = if literals { &summary.literals[..] } else { &[] };
            for literal in literals {
                let Some(symbol) = self.scope_symbol(instance, literal.scope) else {
                    continue;
                };
                self.facts.insert(
                    "rust:literal",
                    vec![
                        Arc::clone(&self.graph.symbol(symbol).id).into(),
                        literal.kind.as_str().into(),
                        atoms.get(&literal.text),
                        Arc::clone(&file).into(),
                        literal.line.into(),
                    ],
                );
            }
        }
    }

    fn function_facts(&mut self, symbol: SymbolIx, function: &'a Function, atoms: &mut Atoms<'a>) {
        let id: FactValue = Arc::clone(&self.graph.symbol(symbol).id).into();
        let count = u32::try_from(function.params.len()).unwrap_or(u32::MAX);
        self.fact("rust:lines", || vec![id.clone(), function.lines.into()]);
        self.fact("rust:params", || vec![id.clone(), count.into()]);
        if self.wanted.wants("rust:param") {
            for (index, param) in (0u32..).zip(&function.params) {
                let row = vec![
                    id.clone(),
                    index.into(),
                    atoms.get(&param.name),
                    atoms.get(&param.ty),
                ];
                self.facts.insert("rust:param", row);
            }
        }
        if self.wanted.wants("rust:returns") {
            let row = vec![id.clone(), atoms.get(&function.returns)];
            self.facts.insert("rust:returns", row);
        }
        let Some(body) = &function.body else { return };
        self.fact("rust:nesting", || vec![id.clone(), body.nesting.into()]);
        self.fact("rust:body_hash", || {
            vec![id.clone(), body.hash.as_str().into()]
        });
        if self.wanted.wants("rust:body_shape") {
            let row = vec![id.clone(), atoms.get(&body.shape)];
            self.facts.insert("rust:body_shape", row);
        }
        if let Some(to) = self.forwards(symbol, function) {
            self.fact("rust:forwards", || vec![id.clone(), to.into()]);
        }
        if let Some(Forward::Method(name)) = &body.forwards
            && self.wanted.wants("rust:delegates")
        {
            let row = vec![id, atoms.get(name)];
            self.facts.insert("rust:delegates", row);
        }
    }

    /// What `function`'s body only calls, if it's a path: resolved whether or not
    /// `rust:forwards` is wanted, as resolving it may name an external symbol, and the
    /// graph is the same whatever is wanted.
    fn forwards(&mut self, symbol: SymbolIx, function: &Function) -> Option<Arc<str>> {
        let Some(Forward::Call(path)) = function.body.as_ref()?.forwards.as_ref() else {
            return None;
        };
        let to = match self.resolve_path(symbol, path, ns_of(PathKind::Call))? {
            Target::Symbol(to) => to,
            Target::External(segments) => self.graph.external(&segments),
        };
        Some(Arc::clone(&self.graph.symbol(to).id))
    }

    /// Adds the row `row` makes to `relation`, if it's wanted.
    fn fact(&mut self, relation: &'static str, row: impl FnOnce() -> Vec<FactValue>) {
        if self.wanted.wants(relation) {
            self.facts.insert(relation, row());
        }
    }

    /// Each crate, and every workspace crate it depends on, directly or not.
    fn reachable_crates(&self) -> Vec<FxHashSet<usize>> {
        (0..self.tree.crates.len())
            .map(|krate| {
                let mut reached = FxHashSet::default();
                let mut stack = vec![krate];
                while let Some(next) = stack.pop() {
                    if reached.insert(next) {
                        stack.extend(self.tree.crates[next].externs.values().flatten());
                    }
                }
                reached
            })
            .collect()
    }

    /// The symbols only compiled for tests: items under `#[cfg(test)]`, `#[test]`
    /// functions, and everything in them.
    fn test_only(&self) -> FxHashSet<SymbolIx> {
        let mut symbols: Vec<(SymbolIx, Origin)> = self
            .origins
            .iter()
            .map(|(&ix, &origin)| (ix, origin))
            .collect();
        // A parent is created before its children, so it comes first.
        symbols.sort_unstable_by_key(|(ix, _)| *ix);
        let mut test_only = FxHashSet::default();
        for (ix, origin) in symbols {
            let parent_test = self
                .graph
                .symbol(ix)
                .parent
                .is_some_and(|parent| test_only.contains(&parent));
            // A crate has no item.
            let Some(item_ix) = origin.item else { continue };
            let item = self.item(origin.instance, item_ix);
            let is_test = item.cfg_test
                || item
                    .attributes
                    .iter()
                    .any(|attr| attr == "test" || attr.ends_with("::test"));
            if parent_test || is_test {
                test_only.insert(ix);
            }
        }
        test_only
    }

    // Facts.

    fn item_facts(&mut self) {
        if !self.wanted.any(&ITEM_RELATIONS) {
            return;
        }
        let symbols: Vec<(SymbolIx, Origin)> = {
            let mut symbols: Vec<_> = self
                .origins
                .iter()
                .map(|(&ix, &origin)| (ix, origin))
                .collect();
            symbols.sort_unstable_by_key(|(ix, _)| *ix);
            symbols
        };
        let test_only = self.test_only();
        let mut unsafe_scopes: FxHashSet<SymbolIx> = FxHashSet::default();
        for instance in 0..self.tree.instances.len() {
            for &scope in &self.summary(instance).unsafe_blocks {
                if let Some(symbol) = self.scope_symbol(instance, scope) {
                    unsafe_scopes.insert(symbol);
                }
            }
        }
        for (ix, origin) in symbols {
            let id: FactValue = Arc::clone(&self.graph.symbol(ix).id).into();
            // A crate has no item.
            let Some(item_ix) = origin.item else { continue };
            let item = self.item(origin.instance, item_ix);
            if test_only.contains(&ix) {
                self.fact("rust:test_only", || vec![id.clone()]);
            }
            if item.is_unsafe || unsafe_scopes.contains(&ix) {
                self.fact("rust:unsafe", || vec![id.clone()]);
            }
            if !matches!(item.kind, ItemKind::Impl { .. }) {
                self.fact("rust:visibility", || {
                    vec![id.clone(), item.visibility.as_fact().as_str().into()]
                });
            }
            for attribute in &item.attributes {
                self.fact("rust:attribute", || {
                    vec![id.clone(), attribute.as_str().into()]
                });
            }
            for derive in &item.derives {
                self.fact("rust:derive", || vec![id.clone(), derive.as_str().into()]);
            }
        }
        for file in &self.tree.files {
            if let Some(error) = &file.summary.error {
                self.fact("rust:parse_error", || {
                    vec![Arc::clone(&file.name).into(), error.as_str().into()]
                });
            }
        }
    }

    fn impl_facts(&mut self) {
        if !self
            .wanted
            .any(&["rust:trait_impl", "rust:inherent_impl", "rust:impl_count"])
        {
            return;
        }
        let mut counts: FxHashMap<SymbolIx, usize> = FxHashMap::default();
        for (ix, symbol) in self.graph.symbols() {
            if symbol.kind == SymbolKind::Trait {
                counts.insert(ix, 0);
            }
        }
        let trait_impls = std::mem::take(&mut self.trait_impls);
        for (impl_, ty, trait_) in &trait_impls {
            if let Target::Symbol(trait_symbol) = trait_ {
                *counts.entry(*trait_symbol).or_default() += 1;
            }
            let row = vec![
                Arc::clone(&self.graph.symbol(*impl_).id).into(),
                self.target_id(ty).as_str().into(),
                self.target_id(trait_).as_str().into(),
            ];
            self.fact("rust:trait_impl", || row);
        }
        let inherent = std::mem::take(&mut self.inherent_impls);
        for (impl_, ty) in &inherent {
            let row = vec![
                Arc::clone(&self.graph.symbol(*impl_).id).into(),
                self.target_id(ty).as_str().into(),
            ];
            self.fact("rust:inherent_impl", || row);
        }
        let mut counts: Vec<(SymbolIx, usize)> = counts.into_iter().collect();
        counts.sort_unstable();
        for (trait_, count) in counts {
            let row = vec![
                Arc::clone(&self.graph.symbol(trait_).id).into(),
                count.into(),
            ];
            self.fact("rust:impl_count", || row);
        }
    }
}

/// A name the standard prelude brings into every module, as its `std` path. Macros are
/// `std::name`, as `#[macro_export]` puts them.
fn prelude(name: &str, ns: Ns) -> Option<Target> {
    let path: &[&str] = if ns == Ns::Macro {
        match name {
            "assert" | "assert_eq" | "assert_ne" | "cfg" | "column" | "compile_error"
            | "concat" | "dbg" | "debug_assert" | "debug_assert_eq" | "debug_assert_ne" | "env"
            | "eprint" | "eprintln" | "file" | "format" | "format_args" | "include"
            | "include_bytes" | "include_str" | "line" | "matches" | "module_path"
            | "option_env" | "panic" | "print" | "println" | "stringify" | "thread_local"
            | "todo" | "unimplemented" | "unreachable" | "vec" | "write" | "writeln" => {
                &["std", name]
            }
            _ => return None,
        }
    } else {
        match name {
            "Option" => &["std", "option", "Option"],
            "Some" | "None" => &["std", "option", "Option", name],
            "Result" => &["std", "result", "Result"],
            "Ok" | "Err" => &["std", "result", "Result", name],
            "Vec" => &["std", "vec", "Vec"],
            "String" | "ToString" => &["std", "string", name],
            "Box" => &["std", "boxed", "Box"],
            "ToOwned" => &["std", "borrow", "ToOwned"],
            "Clone" => &["std", "clone", "Clone"],
            "Copy" | "Send" | "Sized" | "Sync" | "Unpin" => &["std", "marker", name],
            "Default" => &["std", "default", "Default"],
            "Drop" | "Fn" | "FnMut" | "FnOnce" => &["std", "ops", name],
            "drop" => &["std", "mem", "drop"],
            "Iterator"
            | "IntoIterator"
            | "Extend"
            | "DoubleEndedIterator"
            | "ExactSizeIterator" => &["std", "iter", name],
            "From" | "Into" | "TryFrom" | "TryInto" | "AsRef" | "AsMut" => {
                &["std", "convert", name]
            }
            "Eq" | "PartialEq" | "Ord" | "PartialOrd" => &["std", "cmp", name],
            _ => return None,
        }
    };
    Some(Target::External(
        path.iter().map(|&segment| segment.to_owned()).collect(),
    ))
}

/// More method candidates than this and a call is too ambiguous to be an edge.
const MAX_METHOD_CANDIDATES: usize = 8;

/// The relations [`Builder::item_facts`] writes.
const ITEM_RELATIONS: [&str; 6] = [
    "rust:test_only",
    "rust:unsafe",
    "rust:visibility",
    "rust:attribute",
    "rust:derive",
    "rust:parse_error",
];

/// The relations [`Builder::function_facts`] writes.
const FUNCTION_RELATIONS: [&str; 9] = [
    "rust:lines",
    "rust:params",
    "rust:param",
    "rust:returns",
    "rust:nesting",
    "rust:body_hash",
    "rust:body_shape",
    "rust:forwards",
    "rust:delegates",
];

/// Paths that can't be resolved without types or generics, and aren't worth reporting:
/// `Self::Item` in a trait, `T::default()`.
fn is_unknowable(path: &RustPath) -> bool {
    let first = path.segments[0].as_str();
    first == "Self"
        || (first.len() == 1 && first.chars().all(|ch| ch.is_ascii_uppercase()))
        || is_primitive(first)
}

fn is_primitive(name: &str) -> bool {
    matches!(
        name,
        "bool"
            | "char"
            | "str"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "f32"
            | "f64"
    )
}

fn ix_u32(ix: usize) -> ItemIx {
    ItemIx::try_from(ix).expect("fewer than 2^32 items")
}

/// `rust:comment(C, Kind, Text, File, Line)`, `rust:comment_word(C, Word)` and
/// `rust:comment_code_word(C, Word)`, as `ts:comment` and its words are: `C` is the file
/// and the comment's place in it (`src/lib.rs~c3`).
fn comment_facts<'a>(
    facts: &mut FactSet,
    atoms: &mut Atoms<'a>,
    file: &Arc<str>,
    comments: &'a [crate::summary::Comment],
) {
    for (n, comment) in comments.iter().enumerate() {
        let id: FactValue = FactValue::Str(format!("{file}~c{n}").into());
        facts.insert(
            "rust:comment",
            vec![
                id.clone(),
                comment.kind.as_str().into(),
                atoms.get(&comment.text),
                Arc::clone(file).into(),
                comment.line.into(),
            ],
        );
        for word in anvil_graph::words(&comment.text) {
            facts.insert("rust:comment_word", vec![id.clone(), word.as_str().into()]);
        }
        for word in comment
            .code
            .as_deref()
            .map_or_else(Vec::new, anvil_graph::code_words)
        {
            facts.insert(
                "rust:comment_code_word",
                vec![id.clone(), word.as_str().into()],
            );
        }
    }
}
