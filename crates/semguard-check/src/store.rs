//! The facts as datafox reads them:
//! - [`FactIndex`] indexes a [`FactSet`] on demand by column hash (zero upfront dictionary
//!   numbering, zero string copies).
//! - [`StoreStorage::Numbered`] wraps pre-numbered [`datafox::NumberedFacts`] directly
//!   (used by full-AST per-file extractors, skipping `FactSet` and `Value` allocation).

use std::hash::BuildHasher;
use std::slice;
use std::sync::{Arc, OnceLock};

use datafox::{
    FactEstimate, FactScan, FactStore, FactTuple, InMemoryStorage, NumberedFacts, Value,
    matches_pattern,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use semguard_graph::{FactSet, FactValue};

/// One relation's tuples, and an index per column, from a value's hash to the tuples with
/// that value in that column.
struct Relation {
    tuples: Vec<FactTuple>,
    columns: Vec<OnceLock<FxHashMap<u64, Vec<u32>>>>,
}

impl Relation {
    fn new(tuples: Vec<FactTuple>) -> Self {
        let arity = tuples.iter().map(Vec::len).max().unwrap_or(0);
        Self {
            tuples,
            columns: (0..arity).map(|_| OnceLock::new()).collect(),
        }
    }

    fn column(&self, column: usize) -> Option<&FxHashMap<u64, Vec<u32>>> {
        let index = self.columns.get(column)?;
        Some(index.get_or_init(|| {
            let mut index: FxHashMap<u64, Vec<u32>> = FxHashMap::default();
            for (ix, tuple) in self.tuples.iter().enumerate() {
                let ix = u32::try_from(ix).expect("fewer than 2^32 tuples in a relation");
                if let Some(value) = tuple.get(column) {
                    index.entry(hash(value)).or_default().push(ix);
                }
            }
            index
        }))
    }

    fn candidates(&self, pattern: &[Option<Value>]) -> Option<Candidates<'_>> {
        let mut best: Option<&[u32]> = None;
        for (column, value) in pattern.iter().enumerate() {
            let Some(value) = value else { continue };
            let ixs = self.column(column)?.get(&hash(value))?;
            if best.is_none_or(|best| ixs.len() < best.len()) {
                best = Some(ixs);
            }
        }
        Some(best.map_or(Candidates::All(self.tuples.len()), Candidates::Some))
    }
}

enum Candidates<'a> {
    All(usize),
    Some(&'a [u32]),
}

fn hash(value: &Value) -> u64 {
    FxBuildHasher.hash_one(value)
}

fn value(value: &FactValue) -> Value {
    match value {
        FactValue::Str(text) => Value::String(Arc::clone(text)),
        FactValue::Int(number) => Value::Integer(*number),
    }
}

/// The relations some queries read, for datafox, indexed lazily by column hash.
pub struct FactIndex {
    relations: FxHashMap<String, Relation>,
}

impl FactIndex {
    /// The `wanted` relations of `facts`. A relation no query names is never converted.
    #[must_use]
    pub fn new<'a>(facts: &FactSet, wanted: impl IntoIterator<Item = &'a str>) -> Self {
        let mut relations = FxHashMap::default();
        for name in wanted {
            if relations.contains_key(name) {
                continue;
            }
            let tuples: Vec<FactTuple> = facts
                .get(name)
                .iter()
                .map(|tuple| tuple.iter().map(value).collect())
                .collect();
            relations.insert(name.to_owned(), Relation::new(tuples));
        }
        Self { relations }
    }
}

/// Backing storage for [`crate::evaluate::Store`]: either a lazy [`FactIndex`] over
/// [`FactSet`] or pre-numbered dense [`NumberedFacts`].
pub enum StoreStorage {
    Index(FactIndex),
    Numbered(InMemoryStorage),
}

impl StoreStorage {
    #[must_use]
    pub fn from_facts<'a>(facts: &FactSet, wanted: impl IntoIterator<Item = &'a str>) -> Self {
        Self::Index(FactIndex::new(facts, wanted))
    }

    #[must_use]
    pub fn from_numbered(numbered: NumberedFacts) -> Self {
        Self::Numbered(InMemoryStorage::from_numbered(numbered))
    }
}

/// The tuples of one relation that match a pattern.
pub enum Scan<'store, 'pattern> {
    Empty,
    All {
        tuples: slice::Iter<'store, FactTuple>,
        pattern: &'pattern [Option<Value>],
    },
    Indexed {
        tuples: &'store [FactTuple],
        ixs: slice::Iter<'store, u32>,
        pattern: &'pattern [Option<Value>],
    },
    Numbered(FactScan<'store, 'pattern>),
}

impl<'store> Iterator for Scan<'store, '_> {
    type Item = &'store FactTuple;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::All { tuples, pattern } => tuples.find(|tuple| matches_pattern(pattern, tuple)),
            Self::Indexed {
                tuples,
                ixs,
                pattern,
            } => ixs
                .map(|&ix| &tuples[ix as usize])
                .find(|tuple| matches_pattern(pattern, tuple)),
            Self::Numbered(scan) => scan.next(),
        }
    }
}

impl FactStore for FactIndex {
    type Scan<'store, 'pattern>
        = Scan<'store, 'pattern>
    where
        Self: 'store;

    fn scan<'store, 'pattern>(
        &'store self,
        predicate: &str,
        pattern: &'pattern [Option<Value>],
    ) -> Self::Scan<'store, 'pattern> {
        let Some(relation) = self.relations.get(predicate) else {
            return Scan::Empty;
        };
        match relation.candidates(pattern) {
            None => Scan::Empty,
            Some(Candidates::All(_)) => Scan::All {
                tuples: relation.tuples.iter(),
                pattern,
            },
            Some(Candidates::Some(ixs)) => Scan::Indexed {
                tuples: &relation.tuples,
                ixs: ixs.iter(),
                pattern,
            },
        }
    }

    fn estimate(&self, predicate: &str, pattern: &[Option<Value>]) -> FactEstimate {
        let Some(relation) = self.relations.get(predicate) else {
            return FactEstimate::exact(0);
        };
        match relation.candidates(pattern) {
            None => FactEstimate::exact(0),
            Some(Candidates::All(rows)) => FactEstimate::upper_bound(rows),
            Some(Candidates::Some(ixs)) => FactEstimate::upper_bound(ixs.len()),
        }
    }
}

impl FactStore for StoreStorage {
    type Scan<'store, 'pattern>
        = Scan<'store, 'pattern>
    where
        Self: 'store;

    fn scan<'store, 'pattern>(
        &'store self,
        predicate: &str,
        pattern: &'pattern [Option<Value>],
    ) -> Self::Scan<'store, 'pattern> {
        match self {
            Self::Index(index) => index.scan(predicate, pattern),
            Self::Numbered(storage) => Scan::Numbered(storage.scan(predicate, pattern)),
        }
    }

    fn estimate(&self, predicate: &str, pattern: &[Option<Value>]) -> FactEstimate {
        match self {
            Self::Index(index) => index.estimate(predicate, pattern),
            Self::Numbered(storage) => storage.estimate(predicate, pattern),
        }
    }

    fn numbered(&self) -> Option<&NumberedFacts> {
        match self {
            Self::Index(_) => None,
            Self::Numbered(storage) => storage.numbered(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use datafox::NumberedFactsBuilder;

    fn row(values: &[&str]) -> Vec<FactValue> {
        values.iter().map(|s| FactValue::from(*s)).collect()
    }

    #[test]
    fn scans_only_wanted_relations_and_supports_numbered_storage() {
        let mut facts = FactSet::new();
        facts.insert("edge", row(&["a", "b"]));
        facts.insert("edge", row(&["a", "c"]));
        facts.insert("unused", row(&["x"]));

        let index = FactIndex::new(&facts, ["edge"]);
        let from_a = [Some(Value::string("a")), None];
        assert_eq!(index.scan("edge", &from_a).count(), 2);
        assert_eq!(index.estimate("edge", &from_a).rows, 2);
        assert_eq!(index.scan("unused", &[None]).count(), 0);

        let mut builder = NumberedFactsBuilder::new();
        let a = builder.str("a");
        let b = builder.str("b");
        builder.push("edge", &[a, b]);
        let numbered = StoreStorage::from_numbered(builder.finish());
        assert!(numbered.numbered().is_some());
        assert_eq!(numbered.scan("edge", &from_a).count(), 1);
    }
}
