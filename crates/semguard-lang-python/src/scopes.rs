//! How Python looks names up: a name is its module's (what it declares at its top
//! level), or what one of its file's imports binds it to, or one a `*` import brings;
//! `self.x` and `cls.x` are the enclosing class's member `x`. An imported name stands
//! for its absolute path (`from ..models import User` makes `User` `app.models.User`),
//! which names the project's module with the longest prefix of it, then that module's
//! members, or what that module imports: a re-export, as a package's `__init__.py`
//! makes (`from httpx import Client` is `httpx._client.Client`). A name in a class body
//! doesn't name the class's members.

use rustc_hash::FxHashMap;
use semguard_graph::SymbolIx;
use semguard_lang::Unit;
use semguard_lang::resolve::{FamilyIx, File, Here, Index, Named, Part, Scopes, Start};
use semguard_lang::summary::{Decl, DeclKind, Import};

use crate::module_name;

/// What makes declarations one family: a module is its unit's module of that dotted
/// name; a class is its file's class of that qualified name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Module { unit: usize, name: String },
    Class { file: String, name: String },
}

/// A module of the project.
#[derive(Debug, Clone, Copy)]
struct Module {
    unit: usize,
    family: FamilyIx,
    /// Its file's symbol.
    symbol: SymbolIx,
}

/// What Python's names are looked up in.
pub struct PythonScopes {
    units: Vec<Unit>,
    /// Each module by its dotted name, in each unit that has one of that name.
    modules: FxHashMap<String, Vec<Module>>,
    /// Each file's module, by the file's path.
    files: FxHashMap<String, FileModule>,
    /// What each module's imports bind, by the module's family: what it re-exports.
    bindings: FxHashMap<FamilyIx, Bindings>,
}

/// How many re-exports a name is followed through: a package's `__init__.py` that
/// imports from a module that imports from another, and no further, so a cycle of
/// imports ends.
const MAX_REEXPORTS: usize = 4;

/// What a file's imports bind in its module.
#[derive(Default, Clone)]
struct Bindings {
    /// Each name an import binds, and the absolute path it stands for: `import os.path`
    /// binds `os` to `os`, `from . import models as m` in `app` binds `m` to
    /// `app.models`.
    aliases: FxHashMap<String, Vec<String>>,
    /// The absolute paths of the modules its `*` imports name.
    stars: Vec<Vec<String>>,
}

/// The module a file is.
struct FileModule {
    /// Its dotted name: `app.models`; `""` for a source root's `__init__.py`.
    name: String,
    /// Whether it's a package's `__init__.py`: a relative import starts in it, not
    /// in the package above.
    is_package: bool,
    module: Module,
}

/// What a file's imports bring into scope.
#[derive(Default)]
pub struct Imports {
    /// Each name an import binds, and the absolute path it stands for.
    aliases: FxHashMap<String, Vec<String>>,
    /// The project's modules a `*` import names.
    stars: Vec<FamilyIx>,
}

impl PythonScopes {
    /// The module of `name`: the one in `unit` if it has one, else the first unit's.
    fn module(&self, name: &str, unit: usize) -> Option<Module> {
        let candidates = self.modules.get(name)?;
        candidates
            .iter()
            .find(|module| module.unit == unit)
            .or_else(|| candidates.first())
            .copied()
    }

    /// The project's module the longest prefix of `path` names, and how many of its
    /// names that is.
    fn longest_module(&self, path: &[String], unit: usize) -> Option<(Module, usize)> {
        (1..=path.len()).rev().find_map(|at| {
            let name = path[..at].join(".");
            self.module(&name, unit).map(|module| (module, at))
        })
    }

    /// The absolute path `import` of `file` names: a relative one's from its file's
    /// package. `None` for one that climbs above its source root.
    fn absolute(&self, file: &File<'_>, import: &Import) -> Option<Vec<String>> {
        if import.level == 0 {
            return Some(import.path.clone());
        }
        let own = self.files.get(file.name)?;
        let mut package: Vec<&str> = if own.name.is_empty() {
            Vec::new()
        } else {
            own.name.split('.').collect()
        };
        if !own.is_package {
            package.pop();
        }
        for _ in 1..import.level {
            package.pop()?;
        }
        let mut path: Vec<String> = package.into_iter().map(str::to_owned).collect();
        path.extend(import.path.iter().cloned());
        Some(path)
    }

    /// What `file`'s imports bind.
    fn bind(&self, file: &File<'_>) -> Bindings {
        let mut bindings = Bindings::default();
        for import in &file.summary.imports {
            let Some(path) = self.absolute(file, import) else {
                continue;
            };
            if import.is_static {
                bindings.stars.push(path);
            } else if let Some(alias) = &import.alias {
                bindings.aliases.insert(alias.clone(), path);
            } else if let Some(first) = path.first() {
                // `import os.path` binds `os`.
                bindings.aliases.insert(first.clone(), vec![first.clone()]);
            }
        }
        bindings
    }

    /// Where the absolute `path` starts: the project's module of its longest prefix,
    /// or what that module re-exports by the next name, when it doesn't declare it.
    fn absolute_start(&self, index: &Index<Key>, path: &[String], unit: usize) -> Option<Start> {
        let (module, at) = self.longest_module(path, unit)?;
        let reexported = path
            .get(at)
            .filter(|name| index.member(module.family, name).is_none())
            .and_then(|name| self.reexported(index, module, name, unit, 0));
        match reexported {
            Some(symbol) => Some(Start::Symbol { symbol, at: at + 1 }),
            None => index.start(Some(module.family), at),
        }
    }

    /// The project's symbol `module` binds `name` to by importing it: by name, or
    /// through a `*` import.
    fn reexported(
        &self,
        index: &Index<Key>,
        module: Module,
        name: &str,
        unit: usize,
        depth: usize,
    ) -> Option<SymbolIx> {
        if depth == MAX_REEXPORTS {
            return None;
        }
        let bindings = self.bindings.get(&module.family)?;
        if let Some(path) = bindings.aliases.get(name) {
            return self.declared(index, path, unit, depth + 1);
        }
        bindings.stars.iter().find_map(|star| {
            let mut path = star.clone();
            path.push(name.to_owned());
            self.declared(index, &path, unit, depth + 1)
        })
    }

    /// The project's symbol all of the absolute `path` names: a module, a module's
    /// member, or what a module re-exports.
    fn declared(
        &self,
        index: &Index<Key>,
        path: &[String],
        unit: usize,
        depth: usize,
    ) -> Option<SymbolIx> {
        let (module, at) = self.longest_module(path, unit)?;
        match &path[at..] {
            [] => Some(module.symbol),
            [name] => index
                .member(module.family, name)
                .or_else(|| self.reexported(index, module, name, unit, depth)),
            _ => None,
        }
    }
}

impl Scopes for PythonScopes {
    type Key = Key;
    type Imports = Imports;
    const UNIT: &'static str = "package";
    const FILE: &'static str = "module";
    const MEMBERS_IN_SCOPE: bool = false;
    const FILES_ARE_MODULES: bool = true;

    fn new(units: &[Unit]) -> Self {
        Self {
            units: units.to_vec(),
            modules: FxHashMap::default(),
            files: FxHashMap::default(),
            bindings: FxHashMap::default(),
        }
    }

    fn key(&self, file: &File<'_>, decl: &Decl, outer: Option<&Key>) -> Key {
        match outer {
            Some(Key::Class { file, name }) => Key::Class {
                file: file.clone(),
                name: format!("{name}.{}", decl.name),
            },
            Some(Key::Module { .. }) | None => Key::Class {
                file: file.name.to_owned(),
                name: decl.name.clone(),
            },
        }
    }

    fn file(&mut self, index: &mut Index<Key>, file: &File<'_>, symbol: SymbolIx) {
        let name = module_name(&self.units[file.unit].dir, file.name);
        let is_package = file.name.ends_with("__init__.py");
        let key = Key::Module {
            unit: file.unit,
            name: name.clone(),
        };
        let family = index.family(key);
        index.declare(family, symbol, Part::Primary);
        let module = Module {
            unit: file.unit,
            family,
            symbol,
        };
        if !name.is_empty() {
            self.modules.entry(name.clone()).or_default().push(module);
        }
        let own = FileModule {
            name,
            is_package,
            module,
        };
        self.files.insert(file.name.to_owned(), own);
        let bindings = self.bind(file);
        self.bindings.insert(family, bindings);
    }

    fn top_level(
        &mut self,
        index: &mut Index<Key>,
        file: &File<'_>,
        decl: &Decl,
        _family: Option<FamilyIx>,
        symbol: SymbolIx,
    ) {
        if let Some(own) = self.files.get(file.name) {
            index.add_member(own.module.family, &decl.name, symbol);
        }
    }

    fn imports(&self, _index: &Index<Key>, file: &File<'_>) -> Imports {
        let Bindings { aliases, stars } = self
            .files
            .get(file.name)
            .and_then(|own| self.bindings.get(&own.module.family))
            .cloned()
            .unwrap_or_default();
        let stars = stars
            .iter()
            .filter_map(|path| self.module(&path.join("."), file.unit))
            .map(|module| module.family)
            .collect();
        Imports { aliases, stars }
    }

    fn imported(&self, file: &File<'_>, import: &Import, _units: &[SymbolIx]) -> Option<SymbolIx> {
        let path = self.absolute(file, import)?;
        let (module, _) = self.longest_module(&path, file.unit)?;
        Some(module.symbol)
    }

    fn alias<'i>(&self, imports: &'i Imports, first: &str) -> Option<&'i [String]> {
        imports.aliases.get(first).map(Vec::as_slice)
    }

    fn top(
        &self,
        index: &Index<Key>,
        here: &Here<'_>,
        imports: &Imports,
        named: Named<'_>,
    ) -> Option<Start> {
        let file = here.file;
        let path = match named {
            Named::Aliased(path) => return self.absolute_start(index, path, file.unit),
            Named::Written(path) => path,
        };
        let first = path[0].as_str();
        if matches!(first, "self" | "cls") {
            let family = enclosing_class(here)?;
            return Some(Start::Family { family, at: 1 });
        }
        let module = self.files.get(file.name)?.module;
        let own = index.member(module.family, first);
        let starred = || {
            imports
                .stars
                .iter()
                .find_map(|&family| index.member(family, first))
        };
        let symbol = own.or_else(starred)?;
        Some(Start::Symbol { symbol, at: 1 })
    }
}

/// The family of the class nearest the declaration `here` is in, if one encloses it.
fn enclosing_class(here: &Here<'_>) -> Option<FamilyIx> {
    let decls = &here.file.summary.decls;
    let mut scope = here.scope;
    while let Some(decl) = scope {
        let ix = decl as usize;
        if decls[ix].kind == DeclKind::Class {
            return here.families[ix];
        }
        scope = decls[ix].parent;
    }
    None
}
