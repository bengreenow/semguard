//! How most languages with packages or modules look a name up (RFD0016): among the
//! members of the types a name is written in, then among its unit's top-level
//! declarations, then those of the units its file imports. A name may be qualified by a
//! unit (`fmt.Println`, `App.User`). Go's grammar and Swift's frontend both use it.

use std::marker::PhantomData;

use rustc_hash::FxHashMap;
use semguard_graph::SymbolIx;

use crate::resolve::{FamilyIx, File, Here, Index, Named, Scopes, Start, common_prefix};
use crate::summary::{Decl, Import};
use crate::unit::Unit;

/// What a language's units and files are, for [`UnitScopes`].
pub trait Units {
    /// What a unit is: `package`, `module`.
    const UNIT: &'static str;
    /// What its files are: a `file` of its unit, which sees the whole unit, or a
    /// `module` of its own, which sees what it imports.
    const FILE: &'static str = "file";
}

/// A type's name in its unit: what makes its declarations parts of one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    unit: usize,
    name: String,
}

/// How most languages with packages look a name up: among the members of the types
/// it's written in, then its unit's top-level declarations, then those of the units its
/// file imports, then by a unit's name (`fmt.Println`, `App.User`). An import names a
/// unit whose directory its path ends with, or whose name is its last.
#[derive(Debug)]
pub struct UnitScopes<U> {
    units: Vec<Unit>,
    /// The project's units, by name.
    by_name: FxHashMap<String, Vec<usize>>,
    /// Each unit's top-level types, by name.
    types: FxHashMap<usize, FxHashMap<String, FamilyIx>>,
    /// Each unit's other top-level declarations, by name.
    top: FxHashMap<usize, FxHashMap<String, Vec<SymbolIx>>>,
    units_are: PhantomData<fn() -> U>,
}

/// The units a file imports, and the names its imports bind to them.
#[derive(Debug)]
pub struct UnitImports {
    units: Vec<usize>,
    aliases: FxHashMap<String, usize>,
}

impl<U: Units> UnitScopes<U> {
    /// The unit `path` names, from `file`: the one whose directory it ends with, else one
    /// named its last name, nearest the file's own.
    fn unit_of(&self, file: &File<'_>, path: &[String]) -> Option<usize> {
        let by_dir = self.units.iter().position(|unit| {
            let dir: Vec<&str> = unit.dir.split('/').filter(|d| *d != ".").collect();
            !dir.is_empty()
                && path.len() >= dir.len()
                && path[path.len() - dir.len()..]
                    .iter()
                    .zip(&dir)
                    .all(|(a, b)| a == b)
        });
        by_dir.or_else(|| self.named(file, path.last()?))
    }

    /// The unit named `name` nearest `file`'s own.
    fn named(&self, file: &File<'_>, name: &str) -> Option<usize> {
        let own = &self.units[file.unit].id;
        self.by_name
            .get(name)?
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

impl<U: Units + 'static> Scopes for UnitScopes<U> {
    type Key = Key;
    type Imports = UnitImports;
    const UNIT: &'static str = U::UNIT;
    const FILE: &'static str = U::FILE;

    fn new(units: &[Unit]) -> Self {
        let mut by_name: FxHashMap<String, Vec<usize>> = FxHashMap::default();
        for (ix, unit) in units.iter().enumerate() {
            by_name.entry(unit.name.clone()).or_default().push(ix);
        }
        Self {
            units: units.to_vec(),
            by_name,
            types: FxHashMap::default(),
            top: FxHashMap::default(),
            units_are: PhantomData,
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

    fn imports(&self, _index: &Index<Key>, file: &File<'_>) -> UnitImports {
        let mut imports = UnitImports {
            units: Vec::new(),
            aliases: FxHashMap::default(),
        };
        for import in &file.summary.imports {
            let Some(unit) = self.unit_of(file, &import.path) else {
                continue;
            };
            imports.units.push(unit);
            let name = import
                .alias
                .clone()
                .unwrap_or_else(|| self.units[unit].name.clone());
            imports.aliases.insert(name, unit);
        }
        imports
    }

    fn imported(&self, file: &File<'_>, import: &Import, units: &[SymbolIx]) -> Option<SymbolIx> {
        self.unit_of(file, &import.path).map(|unit| units[unit])
    }

    fn top(
        &self,
        index: &Index<Key>,
        here: &Here<'_>,
        imports: &UnitImports,
        named: Named<'_>,
    ) -> Option<Start> {
        let path = named.path();
        let file = here.file;
        let units = std::iter::once(file.unit).chain(imports.units.iter().copied());
        for unit in units {
            if let Some(start) = self.in_unit(index, unit, &path[0], 1) {
                return Some(start);
            }
        }
        // `fmt.Println`, `store.Get`: a name qualified by a unit the file imports, or by
        // its name.
        let unit = imports
            .aliases
            .get(&path[0])
            .copied()
            .or_else(|| self.named(file, &path[0]))?;
        self.in_unit(index, unit, path.get(1)?, 2)
    }
}
