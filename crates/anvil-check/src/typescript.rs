//! TypeScript's facts (RFD0004): in memory for a check without a cache; else kept in the
//! project's fact database and brought up to date with the tree by extracting only the
//! files that changed. The project is read through [`Inputs`], so `anvil server` sees a
//! TypeScript file change as it sees a Rust one.
//!
//! Files are checked by the rules that read one file at a time as they're extracted
//! (RFD0005): what those find is kept by the database, beside the file's facts, and its
//! syntax isn't.

use std::path::Path;

use anvil_cache::{Digest, Inputs, Observation, Stat};
use anvil_graph::{FactSet, FactValue};
use anvil_rust::FileStats;
use anvil_store::{FactDb, SourceRecord, StoreError, Writer};
use anvil_ts::{Dep, Extraction, Imports, Walk};

use crate::evaluate::EvalError;
use crate::files::{self, Answer, Checked, FileChecks};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

/// The source of the directories files are in.
const DIRECTORIES: &str = ":directories";
/// The source of the cycles among lifted edges.
const CYCLES: &str = ":cycles";

/// Paths from the project root that `files.exclude` excludes.
pub type Excluded<'a> = &'a (dyn Fn(&str) -> bool + Sync);

/// The project's TypeScript facts, extracted now, and what `checks` found in its files.
pub struct Extracted {
    pub facts: FactSet,
    pub files: FileStats,
    pub checked: Checked,
}

/// Every TypeScript fact of the tree at `root` but their syntax, extracted in parallel as
/// `extraction` asks, each file checked by `checks`.
///
/// # Errors
/// If a rule can't be evaluated.
pub fn in_memory(
    root: &Path,
    excluded: Excluded<'_>,
    extraction: Extraction<'_>,
    checks: &FileChecks<'_>,
    inputs: &Inputs,
) -> Result<Extracted, EvalError> {
    let walk = anvil_ts::walk(root, excluded, inputs);
    let imports = Imports::new(root);
    let extraction = Extraction {
        syntax: checks.syntax(),
        ..extraction
    };
    let extracted: Vec<Done> = walk
        .sources
        .par_iter()
        .filter_map(|path| {
            let text = inputs.read_to_string(&root.join(path)).ok()?;
            Some(extract_checked(&imports, extraction, checks, path, &text))
        })
        .collect();
    let computed = extracted.len();
    let mut facts = FactSet::new();
    let mut checked = Checked::default();
    for file in extracted {
        let (file, found) = file?;
        facts.extend(file);
        checked.add(checks, found);
    }
    checked.took = checks.took();
    let deps = deps(facts.get("dep"));
    facts.extend(anvil_ts::directories(
        walk.sources.iter().map(String::as_str),
    ));
    facts.extend(anvil_ts::cycles(deps));
    Ok(Extracted {
        facts,
        files: FileStats {
            by_stat: 0,
            by_content: 0,
            computed,
        },
        checked,
    })
}

/// What `checks` find in every TypeScript file of the tree at `root`, extracted in
/// parallel as `extraction` asks: each file's facts are dropped once it's checked.
///
/// # Errors
/// If a rule can't be evaluated.
pub fn check_files(
    root: &Path,
    excluded: Excluded<'_>,
    extraction: Extraction<'_>,
    checks: &FileChecks<'_>,
    inputs: &Inputs,
) -> Result<Checked, EvalError> {
    let walk = anvil_ts::walk(root, excluded, inputs);
    let imports = Imports::new(root);
    let extraction = Extraction {
        syntax: checks.syntax(),
        ..extraction
    };
    let found: Vec<Result<Vec<Vec<Answer>>, EvalError>> = walk
        .sources
        .par_iter()
        .filter_map(|path| {
            let text = inputs.read_to_string(&root.join(path)).ok()?;
            let checked = extract_checked(&imports, extraction, checks, path, &text);
            Some(checked.map(|(_, found)| found))
        })
        .collect();
    let mut checked = Checked::default();
    for found in found {
        checked.add(checks, found?);
    }
    checked.took = checks.took();
    Ok(checked)
}

/// Extracts the file at `path` and checks it: its facts but their syntax, and what each of
/// `checks`' rules found in it.
fn extract_checked(
    imports: &Imports,
    extraction: Extraction<'_>,
    checks: &FileChecks<'_>,
    path: &str,
    text: &str,
) -> Result<(FactSet, Vec<Vec<Answer>>), EvalError> {
    let mut facts = anvil_ts::extract(imports, extraction, path, text);
    let found = if checks.is_empty() {
        Vec::new()
    } else {
        checks.check(&facts)?
    };
    facts.retain(|relation| !anvil_ts::is_syntax(relation));
    Ok((facts, found))
}

/// What bringing the database up to date found, and what the files' checks found.
pub struct Synced {
    pub files: FileStats,
    pub checked: Checked,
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
    /// Files whose facts are current, which a rule that reads one file at a time hasn't
    /// checked: to check, not to write again.
    unchecked: Vec<Changed>,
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

    /// Finds the files one of `checks`' rules hasn't checked; a file that changed since it
    /// was looked at is extracted again.
    fn find_unchecked(
        &mut self,
        db: &FactDb,
        root: &Path,
        known: &FxHashMap<String, SourceRecord>,
        checks: &FileChecks<'_>,
        inputs: &Inputs,
    ) -> Result<(), StoreError> {
        let extracting: FxHashSet<&str> = self.changed.iter().map(|c| c.path.as_str()).collect();
        let lacking: Vec<String> = db
            .lacking(checks.keys())?
            .into_iter()
            .filter(|path| anvil_ts::is_source(Path::new(path)))
            .filter(|path| !extracting.contains(path.as_str()))
            .collect();
        let seen: Vec<Seen> = lacking
            .par_iter()
            .map(|path| look(root, path, None, inputs))
            .collect();
        let mut changed = Vec::new();
        for seen in seen {
            let Seen::Changed(file) = seen else {
                continue;
            };
            match known.get(&file.path) {
                Some(known) if known.digest == file.digest.as_ref() => self.unchecked.push(file),
                _ => changed.push(file),
            }
        }
        self.extract_again(changed.into_iter());
        Ok(())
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

/// The `meta` key of the keys the database's files were last checked under: the digest
/// of them. When the rules change, what was kept under others is forgotten.
const CHECKED: &str = "checked";

/// Brings the database up to date with the tree at `root`: extracts the sources that
/// changed, forgets the ones that went away, extracts again those whose imports now
/// resolve elsewhere, then derives directories and cycles. Files are extracted as
/// `extraction` asks: when they were extracted otherwise (or by another version of the
/// extractor), into an empty database, as the relations' columns may be others. Every
/// file extracted is checked by `checks`, and so is every file one of their rules hasn't
/// checked yet; what they find is kept with the file's facts. One transaction: a check
/// sees the facts before it or after it.
///
/// # Errors
/// If the database can't be read or written, or a rule can't be evaluated.
pub fn sync(
    db: &FactDb,
    root: &Path,
    excluded: Excluded<'_>,
    extraction: Extraction<'_>,
    checks: &FileChecks<'_>,
    inputs: &Inputs,
) -> Result<Synced, SyncError> {
    let walk = anvil_ts::walk(root, excluded, inputs);
    let extraction = Extraction {
        syntax: checks.syntax(),
        ..extraction
    };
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
    if !again && !checks.is_empty() {
        plan.find_unchecked(db, root, &known, checks, inputs)?;
    }
    let mut failed = None;
    let work = Work {
        imports: &imports,
        extraction,
        checks,
        walk: &walk,
        again,
        extracted: &extracted,
    };
    let written = db.write(|w| write_plan(w, &work, &plan, &known, &mut failed));
    if let Some(err) = failed {
        return Err(err.into());
    }
    written?;
    Ok(Synced {
        files: plan.files,
        checked: read_checked(db, checks)?,
    })
}

/// Why the database couldn't be brought up to date.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A rule failed on a file: nothing was written.
    #[error(transparent)]
    Rule(#[from] EvalError),
}

/// What writing a plan extracts and checks files with.
struct Work<'a> {
    imports: &'a Imports,
    extraction: Extraction<'a>,
    checks: &'a FileChecks<'a>,
    walk: &'a Walk,
    /// Whether every file is extracted again, into an empty database.
    again: bool,
    /// The digest of the extraction's key.
    extracted: &'a str,
}

/// Writes `plan`: if a rule fails on a file, it's in `failed`, and the change is abandoned.
fn write_plan(
    w: &mut Writer<'_>,
    work: &Work<'_>,
    plan: &Plan,
    known: &FxHashMap<String, SourceRecord>,
    failed: &mut Option<EvalError>,
) -> Result<(), StoreError> {
    if work.again {
        w.clear()?;
    }
    let keys = work.checks.keys();
    let checked = Digest::of_parts(keys.iter().map(String::as_bytes)).to_string();
    if work.again || w.meta(CHECKED)?.unwrap_or_default() != checked {
        w.forget_kept_but(keys)?;
        w.set_meta(CHECKED, &checked)?;
    }
    let edges_moved = write_extracted(w, work, plan, failed)?;
    for (path, stamp) in &plan.touched {
        w.restamp(path, stamp)?;
    }
    for path in &plan.removed {
        w.remove(path)?;
    }
    // Directories change as files come and go; cycles, as the edges between them do.
    let files_moved = !plan.removed.is_empty()
        || plan.changed.iter().any(|c| !known.contains_key(&c.path))
        || !known.contains_key(DIRECTORIES);
    if files_moved {
        let sources = work.walk.sources.iter().map(String::as_str);
        w.replace(DIRECTORIES, b"", b"", &anvil_ts::directories(sources))?;
    }
    if edges_moved || !plan.removed.is_empty() || !known.contains_key(CYCLES) {
        let deps = deps(&w.rows("dep")?);
        w.replace(CYCLES, b"", b"", &anvil_ts::cycles(deps))?;
    }
    if work.again {
        w.set_meta(EXTRACTED, work.extracted)?;
    }
    Ok(())
}

/// How many extracted files wait for the writer: what bounds the memory a first check of
/// a large project takes, as the writer is slower than the extractors.
const WAITING: usize = 256;

/// What a file is extracted for: its facts, written again, and its checks; or its checks
/// alone, its facts being current.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Facts,
    Checks,
}

/// A file extracted, and what its checks found; or the rule that failed on it.
type Done = Result<(FactSet, Vec<Vec<Answer>>), EvalError>;

/// Extracts the changed and unchecked files in parallel and writes each one's facts and
/// what its checks found as it's ready; and whether any one's edges (its `dep` rows) are
/// not what they were. A rule failing on a file is put in `failed`.
fn write_extracted(
    w: &mut Writer<'_>,
    work: &Work<'_>,
    plan: &Plan,
    failed: &mut Option<EvalError>,
) -> Result<bool, StoreError> {
    let files: Vec<(&Changed, Purpose)> = plan
        .changed
        .iter()
        .map(|file| (file, Purpose::Facts))
        .chain(plan.unchecked.iter().map(|file| (file, Purpose::Checks)))
        .collect();
    let (tx, rx) = std::sync::mpsc::sync_channel::<(&Changed, Purpose, Done)>(WAITING);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            files.par_iter().for_each_with(tx, |tx, &(file, purpose)| {
                let done = if anvil_ts::is_source(Path::new(&file.path)) {
                    let path = &file.path;
                    extract_checked(work.imports, work.extraction, work.checks, path, &file.text)
                } else {
                    Ok((FactSet::new(), Vec::new()))
                };
                // The writer stopped on an error, which it returns; the rest is dropped.
                let _ = tx.send((file, purpose, done));
            });
        });
        // On an error the channel closes, and the extractors' sends fail fast.
        let mut edges_moved = false;
        for (file, purpose, done) in rx {
            let (facts, found) = done.map_err(|err| {
                *failed = Some(err);
                StoreError::Abandoned
            })?;
            if purpose == Purpose::Facts {
                edges_moved = edges_moved || moves_edges(w, &file.path, &facts)?;
                w.replace(&file.path, file.digest.as_ref(), &file.stamp, &facts)?;
            }
            for (key, answers) in work.checks.keys().iter().zip(&found) {
                w.keep(&file.path, key, &files::encode(answers))?;
            }
        }
        Ok(edges_moved)
    })
}

/// Whether `facts` has other edges (`dep` rows) than the database has of `path`.
fn moves_edges(w: &Writer<'_>, path: &str, facts: &FactSet) -> Result<bool, StoreError> {
    let mut before = w.rows_of(path, "dep")?;
    let mut after = facts.get("dep").to_vec();
    before.sort_unstable();
    after.sort_unstable();
    Ok(before != after)
}

/// What the database keeps of what `checks` found in its files.
fn read_checked(db: &FactDb, checks: &FileChecks<'_>) -> Result<Checked, StoreError> {
    let mut checked = Checked::default();
    for kept in db.kept(checks.keys())? {
        let Some(rule) = checks.rule_of(&kept.key) else {
            continue;
        };
        let answers = files::decode(&kept.value).ok_or_else(|| {
            StoreError::Read(format!(
                "what {} found in {} is unreadable",
                rule.name, kept.source
            ))
        })?;
        checked.found.extend(
            answers
                .into_iter()
                .map(|answer| (rule.name.clone(), answer)),
        );
    }
    checked.took = checks.took();
    Ok(checked)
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
