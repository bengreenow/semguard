//! How Swift looks names up: among the members of the types a name is written in (with
//! those an extension declares), then among its module's top-level declarations, then
//! those of the project's modules its file imports. A name may be qualified by its
//! module (`App.User`).

use anvil_graph::SymbolIx;
use anvil_lang::Unit;
use anvil_lang::resolve::{FamilyIx, File, Here, Index, Named, Scopes, Start, common_prefix};
use anvil_lang::summary::{Decl, Import};
use rustc_hash::FxHashMap;

/// A type's name in its module: what makes an extension of it part of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    unit: usize,
    name: String,
}

/// What Swift's names are looked up in.
pub struct SwiftScopes {
    units: Vec<Unit>,
    /// The project's modules, by name: an import names one.
    modules: FxHashMap<String, Vec<usize>>,
    /// Each module's top-level types, by name.
    types: FxHashMap<usize, FxHashMap<String, FamilyIx>>,
    /// Each module's top-level declarations that aren't types, by name.
    top: FxHashMap<usize, FxHashMap<String, Vec<SymbolIx>>>,
}

impl SwiftScopes {
    /// The project's module named `name` an import in `file` names: the one nearest the
    /// file's own, if several are.
    fn unit_named(&self, file: &File<'_>, name: &str) -> Option<usize> {
        let candidates = self.modules.get(name)?;
        let own = &self.units[file.unit].id;
        candidates
            .iter()
            .copied()
            .max_by_key(|&ix| common_prefix(&self.units[ix].id, own))
    }

    fn in_unit(&self, index: &Index<Key>, unit: usize, name: &str, at: usize) -> Option<Start> {
        let types = self.types.get(&unit);
        if let Some(start) = index.start(types.and_then(|types| types.get(name)).copied(), at) {
            return Some(start);
        }
        let top = self.top.get(&unit)?.get(name)?;
        Some(Start::Symbol {
            symbol: *top.first()?,
            at,
        })
    }
}

/// The project's modules a file imports.
pub struct Imports(Vec<usize>);

impl Scopes for SwiftScopes {
    type Key = Key;
    type Imports = Imports;
    const UNIT: &'static str = "module";

    fn new(units: &[Unit]) -> Self {
        let mut modules: FxHashMap<String, Vec<usize>> = FxHashMap::default();
        for (ix, unit) in units.iter().enumerate() {
            modules.entry(unit.name.clone()).or_default().push(ix);
        }
        Self {
            units: units.to_vec(),
            modules,
            types: FxHashMap::default(),
            top: FxHashMap::default(),
        }
    }

    fn key(&self, file: &File<'_>, decl: &Decl, outer: Option<&Key>) -> Key {
        match outer {
            Some(outer) => Key {
                unit: outer.unit,
                name: format!("{}.{}", outer.name, decl.name),
            },
            None => Key {
                unit: file.unit,
                name: decl.name.clone(),
            },
        }
    }

    fn top_level(
        &mut self,
        _index: &mut Index<Key>,
        file: &File<'_>,
        decl: &Decl,
        family: Option<FamilyIx>,
        symbol: SymbolIx,
    ) {
        if let Some(family) = family {
            let types = self.types.entry(file.unit).or_default();
            types.entry(decl.name.clone()).or_insert(family);
        } else {
            let top = self.top.entry(file.unit).or_default();
            top.entry(decl.name.clone()).or_default().push(symbol);
        }
    }

    fn imports(&self, _index: &Index<Key>, file: &File<'_>) -> Imports {
        let units = file
            .summary
            .imports
            .iter()
            .filter_map(|import| self.modules.get(&import.path[0]))
            .flatten()
            .copied()
            .collect();
        Imports(units)
    }

    fn imported(&self, file: &File<'_>, import: &Import, units: &[SymbolIx]) -> Option<SymbolIx> {
        self.unit_named(file, &import.path[0])
            .map(|unit| units[unit])
    }

    fn top(
        &self,
        index: &Index<Key>,
        here: &Here<'_>,
        imports: &Imports,
        named: Named<'_>,
    ) -> Option<Start> {
        let path = named.path();
        let file = here.file;
        let units = std::iter::once(file.unit).chain(imports.0.iter().copied());
        for unit in units {
            if let Some(start) = self.in_unit(index, unit, &path[0], 1) {
                return Some(start);
            }
        }
        // `App.User`: a name qualified by its module.
        let unit = self.unit_named(file, &path[0])?;
        self.in_unit(index, unit, path.get(1)?, 2)
    }
}
