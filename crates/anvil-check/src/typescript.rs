//! TypeScript's facts (RFD0004): in memory for a check without a cache; else kept in the
//! project's fact database and brought up to date with the tree by extracting only the
//! files that changed. The project is read through [`Inputs`], so `anvil server` sees a
//! TypeScript file change as it sees a Rust one.

use std::path::Path;

use anvil_cache::{Digest, Inputs, Observation, Stat};
use anvil_graph::{FactSet, FactValue};
use anvil_rust::FileStats;
use anvil_store::{FactDb, SourceRecord, StoreError, Writer};
use anvil_ts::{Dep, Extraction, Imports, Walk};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

/// The source of the directories files are in.
const DIRECTORIES: &str = ":directories";
/// The source of the cycles among lifted edges.
const CYCLES: &str = ":cycles";

/// Paths from the project root that `files.exclude` excludes.
pub type Excluded<'a> = &'a (dyn Fn(&str) -> bool + Sync);

/// The project's TypeScript facts, extracted now.
pub struct Extracted {
    pub facts: FactSet,
    pub files: FileStats,
}

/// Every TypeScript fact of the tree at `root`, extracted in parallel as `extraction`
/// asks.
pub fn in_memory(
    root: &Path,
    excluded: Excluded<'_>,
    extraction: Extraction<'_>,
    inputs: &Inputs,
) -> Extracted {
    let walk = anvil_ts::walk(root, excluded, inputs);
    let imports = Imports::new(root);
    let extracted: Vec<FactSet> = walk
        .sources
        .par_iter()
        .filter_map(|path| {
            let text = inputs.read_to_string(&root.join(path)).ok()?;
            Some(anvil_ts::extract(&imports, extraction, path, &text))
        })
        .collect();
    let computed = extracted.len();
    let mut facts = FactSet::new();
    for file in extracted {
        facts.extend(file);
    }
    let deps = deps(facts.get("dep"));
    facts.extend(anvil_ts::directories(
        walk.sources.iter().map(String::as_str),
    ));
    facts.extend(anvil_ts::cycles(deps));
    Extracted {
        facts,
        files: FileStats {
            by_stat: 0,
            by_content: 0,
            computed,
        },
    }
}

/// What bringing the database up to date found.
pub struct Synced {
    pub files: FileStats,
}

/// A file to extract: new, changed, or with an import that now leads elsewhere.
struct Changed {
    path: String,
    digest: Digest,
    stamp: Vec<u8>,
    text: String,
}

/// What a file of the tree is, next to what the database has of it.
enum Seen {
    /// Its stamp holds: its facts are current, unread.
    Unchanged,
    /// Its content is what its facts were extracted from; it was touched.
    Touched {
        stamp: Vec<u8>,
    },
    Changed(Changed),
    /// It went away while being looked at.
    Gone,
}

/// What to write to bring the database up to date.
#[derive(Default)]
struct Plan {
    files: FileStats,
    changed: Vec<Changed>,
    touched: Vec<(String, Vec<u8>)>,
    removed: Vec<String>,
}

impl Plan {
    /// Whether an unchanged file's import may now lead elsewhere: a file was added or
    /// removed, or a configuration changed.
    fn moves_imports(&self, known: &FxHashMap<String, SourceRecord>) -> bool {
        let added = self.changed.iter().any(|c| !known.contains_key(&c.path));
        let config = self
            .changed
            .iter()
            .map(|c| c.path.as_str())
            .chain(self.removed.iter().map(String::as_str))
            .any(|path| anvil_ts::is_config(Path::new(path)));
        added || config || !self.removed.is_empty()
    }

    /// Takes `moved`, sources looked at as unchanged or touched whose imports now resolve
    /// elsewhere, to extract again: counted as computed, not where they were counted first.
    fn extract_again(&mut self, moved: impl Iterator<Item = Changed>) {
        let start = self.changed.len();
        self.changed.extend(moved);
        let again: FxHashSet<&str> = self.changed[start..]
            .iter()
            .map(|changed| changed.path.as_str())
            .collect();
        let before = self.touched.len();
        self.touched
            .retain(|(path, _)| !again.contains(path.as_str()));
        let were_touched = before - self.touched.len();
        self.files.by_content -= were_touched;
        self.files.by_stat -= again.len() - were_touched;
        self.files.computed += again.len();
    }
}

/// The `meta` key of what the database's files were extracted with: the digest of
/// their extraction's key.
const EXTRACTED: &str = "extracted";

/// Brings the database up to date with the tree at `root`: extracts the sources that
/// changed, forgets the ones that went away, extracts again those whose imports now
/// resolve elsewhere, then derives directories and cycles. Files are extracted as
/// `extraction` asks: when they were extracted otherwise (or by another version of the
/// extractor), into an empty database, as the relations' columns may be others. One
/// transaction: a check sees the facts before it or after it.
///
/// # Errors
/// If the database can't be read or written.
pub fn sync(
    db: &FactDb,
    root: &Path,
    excluded: Excluded<'_>,
    extraction: Extraction<'_>,
    inputs: &Inputs,
) -> Result<Synced, StoreError> {
    let walk = anvil_ts::walk(root, excluded, inputs);
    let extracted = Digest::of_bytes(extraction.key().as_bytes()).to_string();
    let again = db.meta(EXTRACTED)?.unwrap_or_default() != extracted;
    let known: FxHashMap<String, SourceRecord> = if again {
        FxHashMap::default()
    } else {
        db.sources()?
            .into_iter()
            .map(|record| (record.path.clone(), record))
            .collect()
    };
    let mut plan = look_all(root, &walk, &known, inputs);
    let imports = Imports::new(root);
    // Extracted again, every file's imports are resolved as they are now.
    if !again && plan.moves_imports(&known) {
        let moved = moved_imports(db, &imports, &plan)?;
        plan.extract_again(
            moved
                .iter()
                .filter_map(|path| match look(root, path, None, inputs) {
                    Seen::Changed(changed) => Some(changed),
                    _ => None,
                }),
        );
    }
    // Directories change as files come and go; cycles, as the edges between them do.
    let files_moved = !plan.removed.is_empty()
        || plan.changed.iter().any(|c| !known.contains_key(&c.path))
        || !known.contains_key(DIRECTORIES);
    db.write(|w| {
        if again {
            w.clear()?;
        }
        let edges_moved = write_extracted(w, &imports, extraction, &plan.changed)?;
        for (path, stamp) in &plan.touched {
            w.restamp(path, stamp)?;
        }
        for path in &plan.removed {
            w.remove(path)?;
        }
        if files_moved {
            let directories = anvil_ts::directories(walk.sources.iter().map(String::as_str));
            w.replace(DIRECTORIES, b"", b"", &directories)?;
        }
        if edges_moved || !plan.removed.is_empty() || !known.contains_key(CYCLES) {
            let deps = deps(&w.rows("dep")?);
            w.replace(CYCLES, b"", b"", &anvil_ts::cycles(deps))?;
        }
        if again {
            w.set_meta(EXTRACTED, &extracted)?;
        }
        Ok(())
    })?;
    Ok(Synced { files: plan.files })
}

/// How many extracted files wait for the writer: what bounds the memory a first check of
/// a large project takes, as the writer is slower than the extractors.
const WAITING: usize = 256;

/// Extracts the changed files in parallel and writes each one's facts as it's ready; and
/// whether any one's edges (its `dep` rows) are not what they were.
fn write_extracted(
    w: &mut Writer<'_>,
    imports: &Imports,
    extraction: Extraction<'_>,
    changed: &[Changed],
) -> Result<bool, StoreError> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<(&Changed, FactSet)>(WAITING);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            changed.par_iter().for_each_with(tx, |tx, changed| {
                let facts = if anvil_ts::is_source(Path::new(&changed.path)) {
                    anvil_ts::extract(imports, extraction, &changed.path, &changed.text)
                } else {
                    FactSet::new()
                };
                // The writer stopped on an error, which it returns; the rest is dropped.
                let _ = tx.send((changed, facts));
            });
        });
        // On an error the channel closes, and the extractors' sends fail fast.
        let mut edges_moved = false;
        for (changed, facts) in rx {
            if !edges_moved {
                let mut before = w.rows_of(&changed.path, "dep")?;
                let mut after = facts.get("dep").to_vec();
                before.sort_unstable();
                after.sort_unstable();
                edges_moved = before != after;
            }
            w.replace(
                &changed.path,
                changed.digest.as_ref(),
                &changed.stamp,
                &facts,
            )?;
        }
        Ok(edges_moved)
    })
}

/// Looks at every file of the walk next to what the database has of it.
fn look_all(
    root: &Path,
    walk: &Walk,
    known: &FxHashMap<String, SourceRecord>,
    inputs: &Inputs,
) -> Plan {
    let paths: Vec<&String> = walk.sources.iter().chain(&walk.configs).collect();
    let seen: Vec<Seen> = paths
        .par_iter()
        .map(|path| look(root, path, known.get(path.as_str()), inputs))
        .collect();
    let mut plan = Plan::default();
    for (at, (path, seen)) in paths.iter().zip(seen).enumerate() {
        // Configurations are kept to see imports move, but aren't the project's files: a
        // check counts what it extracts facts from, as one without the database does.
        let counted = usize::from(at < walk.sources.len());
        match seen {
            Seen::Unchanged => plan.files.by_stat += counted,
            Seen::Touched { stamp } => {
                plan.files.by_content += counted;
                plan.touched.push(((*path).clone(), stamp));
            }
            Seen::Changed(changed) => {
                plan.files.computed += counted;
                plan.changed.push(changed);
            }
            Seen::Gone => {}
        }
    }
    let present: FxHashSet<&str> = paths.iter().map(|path| path.as_str()).collect();
    plan.removed = known
        .keys()
        .filter(|path| !path.starts_with(':') && !present.contains(path.as_str()))
        .cloned()
        .collect();
    plan
}

/// Looks at the file at `path` next to what the database has of it, recording what was
/// seen in `inputs`.
fn look(root: &Path, path: &str, known: Option<&SourceRecord>, inputs: &Inputs) -> Seen {
    let full = root.join(path);
    let Some(stat) = Stat::of_path(&full) else {
        inputs.kind(&full);
        return Seen::Gone;
    };
    if let Some(known) = known
        && let Ok(observed) = postcard::from_bytes::<Observation>(&known.stamp)
        && observed.holds_for(&stat)
        && let Ok(digest) = <[u8; 32]>::try_from(known.digest.as_slice())
    {
        inputs.saw_read(&full, stat, Digest::from_bytes(digest));
        return Seen::Unchanged;
    }
    let Ok(text) = inputs.read_to_string(&full) else {
        return Seen::Gone;
    };
    let digest = Digest::of_bytes(text.as_bytes());
    let stamp = postcard::to_stdvec(&Observation::new(stat, inputs.started())).unwrap_or_default();
    match known {
        Some(known) if known.digest == digest.as_ref() => Seen::Touched { stamp },
        _ => Seen::Changed(Changed {
            path: path.to_owned(),
            digest,
            stamp,
            text,
        }),
    }
}

/// The unchanged sources one of whose imports now resolves somewhere else.
fn moved_imports(db: &FactDb, imports: &Imports, plan: &Plan) -> Result<Vec<String>, StoreError> {
    let skip: FxHashSet<&str> = plan
        .changed
        .iter()
        .map(|changed| changed.path.as_str())
        .chain(plan.removed.iter().map(String::as_str))
        .collect();
    let rows = db
        .reader()
        .rows("ts:resolved", &[None, None, None])
        .map_err(|err| StoreError::Read(err.to_string()))?;
    let moved: FxHashSet<String> = rows
        .par_iter()
        .filter_map(|row| {
            let [file, specifier, target] = row.as_slice() else {
                return None;
            };
            let (file, specifier, target) = (file.as_str()?, specifier.as_str()?, target.as_str()?);
            let moved = !skip.contains(file) && imports.resolve(file, specifier).id() != target;
            moved.then(|| file.to_owned())
        })
        .collect();
    let mut moved: Vec<String> = moved.into_iter().collect();
    moved.sort_unstable();
    Ok(moved)
}

fn deps(rows: &[Vec<FactValue>]) -> Vec<Dep> {
    rows.iter()
        .filter_map(|row| match row.as_slice() {
            [
                FactValue::Str(parent),
                FactValue::Str(from),
                FactValue::Str(to),
            ] => Some(Dep {
                parent: parent.to_string(),
                from: from.to_string(),
                to: to.to_string(),
            }),
            _ => None,
        })
        .collect()
}
