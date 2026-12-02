//! Compact serializable representation of a TypeScript worktree's cached state: big facts
//! per file (with a per-file string table), kept per-file rule answers, directories, and
//! cycles.

use std::sync::{Arc, OnceLock};

use rustc_hash::{FxHashMap, FxHashSet};
use semguard_cache::{Digest, Observation};
use semguard_graph::{FactSet, FactValue};
use serde::{Deserialize, Serialize};

/// Persisted TypeScript state for one worktree: big facts per file plus kept per-file
/// rule answers, directories, and cycles.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct TsState {
    pub(super) sources: FxHashMap<String, Arc<KeptSource>>,
    pub(super) configs: FxHashMap<String, KeptStamp>,
    pub(super) directories: StoredFacts,
    pub(super) cycles: StoredFacts,
    #[serde(skip)]
    pub(super) decoded_directories: OnceLock<FactSet>,
    #[serde(skip)]
    pub(super) decoded_cycles: OnceLock<FactSet>,
}

impl TsState {
    pub(super) fn directories(&self) -> &FactSet {
        self.decoded_directories
            .get_or_init(|| self.directories.decode())
    }

    pub(super) fn cycles(&self) -> &FactSet {
        self.decoded_cycles.get_or_init(|| self.cycles.decode())
    }
}

/// Stat observation and content digest of a cached file.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct KeptStamp {
    pub(super) observation: Observation,
    pub(super) digest: Digest,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct KeptSource {
    pub(super) stamp: KeptStamp,
    pub(super) facts: StoredFacts,
    pub(super) checked: Vec<KeptAnswers>,
    #[serde(skip)]
    pub(super) decoded: OnceLock<FactSet>,
}

impl KeptSource {
    pub(super) fn facts(&self) -> &FactSet {
        self.decoded.get_or_init(|| self.facts.decode())
    }

    pub(super) fn has_all(&self, keys: &[String]) -> bool {
        let have: FxHashSet<&str> = self
            .checked
            .iter()
            .map(|entry| entry.key.as_str())
            .collect();
        keys.iter().all(|key| have.contains(key.as_str()))
    }

    pub(super) fn with_observation(&self, observation: Observation) -> Self {
        Self {
            stamp: KeptStamp {
                observation,
                digest: self.stamp.digest,
            },
            facts: self.facts.clone(),
            checked: self.checked.clone(),
            decoded: clone_cell(&self.decoded),
        }
    }

    pub(super) fn with_checked(&self, checked: Vec<KeptAnswers>) -> Self {
        Self {
            stamp: self.stamp,
            facts: self.facts.clone(),
            checked,
            decoded: clone_cell(&self.decoded),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct KeptAnswers {
    pub(super) key: String,
    pub(super) bytes: Vec<u8>,
}

pub(super) fn filled_cell(facts: FactSet) -> OnceLock<FactSet> {
    let cell = OnceLock::new();
    let _ = cell.set(facts);
    cell
}

fn clone_cell(cell: &OnceLock<FactSet>) -> OnceLock<FactSet> {
    let out = OnceLock::new();
    if let Some(facts) = cell.get() {
        let _ = out.set(facts.clone());
    }
    out
}

/// Facts of one source file or derived table, interned by string index.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct StoredFacts {
    strings: Vec<String>,
    relations: Vec<StoredRelation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredRelation {
    name: String,
    rows: Vec<Vec<StoredValue>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
enum StoredValue {
    Str(u32),
    Int(i64),
}

impl StoredFacts {
    /// Encodes `facts` with a per-set string table.
    pub(super) fn encode(facts: &FactSet) -> Self {
        let mut strings: Vec<String> = Vec::new();
        let mut index: FxHashMap<&str, u32> = FxHashMap::default();
        let mut relations = Vec::new();
        for (name, tuples) in facts.relations() {
            if tuples.is_empty() {
                continue;
            }
            let rows = tuples
                .iter()
                .map(|tuple| encode_row(tuple, &mut strings, &mut index))
                .collect();
            relations.push(StoredRelation {
                name: (*name).to_owned(),
                rows,
            });
        }
        Self { strings, relations }
    }

    /// Decodes back into a `FactSet`, sharing one `Arc<str>` per interned string.
    pub(super) fn decode(&self) -> FactSet {
        let strings: Vec<Arc<str>> = self.strings.iter().map(|s| Arc::from(s.as_str())).collect();
        let mut facts = FactSet::new();
        for relation in &self.relations {
            let Some(name) = static_relation(&relation.name) else {
                continue;
            };
            for row in &relation.rows {
                facts.insert(name, decode_row(row, &strings));
            }
        }
        facts
    }
}

fn encode_row<'a>(
    tuple: &'a [FactValue],
    strings: &mut Vec<String>,
    index: &mut FxHashMap<&'a str, u32>,
) -> Vec<StoredValue> {
    tuple
        .iter()
        .map(|value| match value {
            FactValue::Str(text) => {
                let id = *index.entry(text.as_ref()).or_insert_with(|| {
                    let id = u32::try_from(strings.len()).unwrap_or(u32::MAX);
                    strings.push(text.to_string());
                    id
                });
                StoredValue::Str(id)
            }
            FactValue::Int(number) => StoredValue::Int(*number),
        })
        .collect()
}

fn decode_row(row: &[StoredValue], strings: &[Arc<str>]) -> Vec<FactValue> {
    row.iter()
        .map(|value| match *value {
            StoredValue::Str(id) => strings
                .get(id as usize)
                .map_or_else(|| FactValue::from(""), |s| FactValue::Str(Arc::clone(s))),
            StoredValue::Int(number) => FactValue::Int(number),
        })
        .collect()
}

/// Maps a persisted relation name back to its static catalog string.
fn static_relation(name: &str) -> Option<&'static str> {
    semguard_graph::CORE_RELATIONS
        .iter()
        .chain(semguard_lang_ts::RELATIONS.iter())
        .find(|relation| relation.name == name)
        .map(|relation| relation.name)
}
