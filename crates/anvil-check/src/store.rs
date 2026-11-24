//! The facts as datafox reads them: only the relations the queries name, with an index per
//! column built the first time a query binds that column.
//!
//! datafox's `InMemoryStorage` indexes every column of every relation as facts are inserted,
//! cloning each value into an ordered map: 620 ms of a 1.1 s cached check of rust-analyzer,
//! for relations no rule reads.

use std::hash::BuildHasher;
use std::slice;
use std::sync::Arc;
use std::sync::OnceLock;

use anvil_graph::{FactSet, FactValue};
use datafox::{FactEstimate, FactStore, FactTuple, Value, matches_pattern};
use rustc_hash::{FxBuildHasher, FxHashMap};

/// One relation's tuples, and an index per column, from a value's hash to the tuples with
/// that value in that column. A hash, not the value, so building an index copies nothing;
/// every scan checks each tuple against the whole pattern, so a collision costs a
/// comparison, never a wrong answer.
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

    /// The tuples that can match `pattern`: those with the rarest of its bound values, or
    /// every tuple if it binds nothing. `None` when a bound value is in no tuple.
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

/// The relations some queries read, for datafox.
pub struct FactIndex {
    relations: FxHashMap<String, Relation>,
}

/// The facts rules see: a project's, and a base revision's as `base:` relations.
#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub now: &'a FactSet,
    pub base: Option<&'a FactSet>,
}

/// What a base revision's relations are named in rules: `base:ref`, `base:rust:visibility`.
pub const BASE: &str = "base:";

impl<'a> Facts<'a> {
    /// A project's facts, without a base.
    #[must_use]
    pub const fn of(now: &'a FactSet) -> Self {
        Self { now, base: None }
    }

    /// The tuples of `relation`: a `base:` one is the base's, empty without a base.
    #[must_use]
    pub fn get(&self, relation: &str) -> &'a [Vec<FactValue>] {
        match relation.strip_prefix(BASE) {
            Some(relation) => self.base.map_or(&[], |base| base.get(relation)),
            None => self.now.get(relation),
        }
    }
}

impl FactIndex {
    /// The `wanted` relations of `facts`. A relation no query names is never converted.
    #[must_use]
    pub fn new<'a>(facts: Facts<'_>, wanted: impl IntoIterator<Item = &'a str>) -> Self {
        let mut relations = FxHashMap::default();
        for name in wanted {
            if relations.contains_key(name) {
                continue;
            }
            let tuples = facts
                .get(name)
                .iter()
                .map(|tuple| tuple.iter().map(value).collect())
                .collect();
            relations.insert(name.to_owned(), Relation::new(tuples));
        }
        Self { relations }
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
            Some(Candidates::All(len)) => FactEstimate::upper_bound(len),
            Some(Candidates::Some(ixs)) => FactEstimate::upper_bound(ixs.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> FactSet {
        let mut facts = FactSet::new();
        for (from, to) in [("a", "b"), ("a", "c"), ("b", "c")] {
            facts.insert("edge", vec![from.into(), to.into()]);
        }
        facts.insert("unread", vec!["x".into()]);
        facts
    }

    fn scan(index: &FactIndex, pattern: &[Option<&str>]) -> Vec<Vec<Value>> {
        let pattern: Vec<Option<Value>> = pattern
            .iter()
            .map(|value| value.map(Value::string))
            .collect();
        index.scan("edge", &pattern).cloned().collect()
    }

    fn strings(values: &[&str]) -> Vec<Value> {
        values.iter().map(|text| Value::string(*text)).collect()
    }

    #[test]
    fn a_scan_matches_the_whole_pattern() {
        let index = FactIndex::new(Facts::of(&facts()), ["edge"]);
        assert_eq!(scan(&index, &[None, None]).len(), 3);
        assert_eq!(
            scan(&index, &[Some("a"), None]),
            [strings(&["a", "b"]), strings(&["a", "c"])]
        );
        assert_eq!(
            scan(&index, &[Some("a"), Some("c")]),
            [strings(&["a", "c"])]
        );
        assert_eq!(scan(&index, &[Some("z"), None]), Vec::<Vec<Value>>::new());
    }

    #[test]
    fn estimates_use_the_rarest_bound_value() {
        let index = FactIndex::new(Facts::of(&facts()), ["edge"]);
        let pattern = [
            Some(Value::String("a".into())),
            Some(Value::String("b".into())),
        ];
        assert_eq!(index.estimate("edge", &pattern).rows, 1);
        assert_eq!(index.estimate("edge", &[None, None]).rows, 3);
    }

    #[test]
    fn relations_no_query_names_are_left_out() {
        let index = FactIndex::new(Facts::of(&facts()), ["edge"]);
        assert_eq!(index.scan("unread", &[None]).count(), 0);
    }
}
