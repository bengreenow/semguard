//! Rules that read the syntax of a language whose files are summarized (Rust's comments,
//! RFD0008; Swift's and C#, RFD0009), checked one file at a time over the syntax its
//! summary has. What each finds in a file is kept by the file's path and content, so a
//! check evaluates them again only in files that changed.

use std::path::Path;
use std::sync::Arc;

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use semguard_cache::{Digest, FileCache, Inputs};
use semguard_graph::FactSet;
use semguard_lang::NumberedFile;
use semguard_lang_rust::FileSource;
use serde::{Deserialize, Serialize};

use crate::evaluate::EvalError;
use crate::files::{self, Answer, Checked, FileChecks};

/// A summarized file: its per-file facts come either as pre-numbered full-AST facts or
/// as a [`FactSet`] from its summary.
pub trait Summarized: Sync {
    /// Its path from the root.
    fn name(&self) -> &str;
    fn digest(&self) -> Digest;
    fn facts(&self) -> FactSet;
    fn numbered(&self, _root: &Path, _inputs: &Inputs) -> Option<NumberedFile> {
        None
    }
}

impl<S: Summarized> Summarized for &S {
    fn name(&self) -> &str {
        (*self).name()
    }

    fn digest(&self) -> Digest {
        (*self).digest()
    }

    fn facts(&self) -> FactSet {
        (*self).facts()
    }

    fn numbered(&self, root: &Path, inputs: &Inputs) -> Option<NumberedFile> {
        (*self).numbered(root, inputs)
    }
}

impl Summarized for FileSource<'_> {
    fn name(&self) -> &str {
        FileSource::name(self)
    }

    fn digest(&self) -> Digest {
        FileSource::digest(self)
    }

    fn facts(&self) -> FactSet {
        FactSet::new()
    }

    fn numbered(&self, root: &Path, inputs: &Inputs) -> Option<NumberedFile> {
        FileSource::numbered(self, root, inputs)
    }
}

impl<F: semguard_lang::Frontend> Summarized for semguard_lang::Source<F> {
    fn name(&self) -> &str {
        &self.name
    }

    fn digest(&self) -> Digest {
        self.digest
    }

    fn facts(&self) -> FactSet {
        semguard_lang::Source::facts(self)
    }

    fn numbered(&self, root: &Path, inputs: &Inputs) -> Option<NumberedFile> {
        semguard_lang::Source::numbered_facts(self, root, inputs)
    }
}

/// What each file's checks found, by its path.
type Kept = FxHashMap<String, KeptFile>;

/// What a file's checks found, as [`files::encode`] keeps it, by each rule's key.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeptFile {
    digest: Digest,
    found: Vec<(String, Vec<u8>)>,
}

impl KeptFile {
    /// What each of `keys` found, if it's kept of a file of content `digest`.
    fn answers(&self, digest: Digest, keys: &[String]) -> Option<Vec<Vec<Answer>>> {
        if self.digest != digest {
            return None;
        }
        keys.iter()
            .map(|key| {
                let (_, bytes) = self.found.iter().find(|(kept, _)| kept == key)?;
                files::decode(bytes)
            })
            .collect()
    }
}

/// What `checks` find in each of `sources`: kept in `cache` as `kept` if it was, else
/// found now and kept.
///
/// # Errors
/// If a rule can't be evaluated.
pub fn check<S: Summarized>(
    checks: &FileChecks<'_>,
    sources: &[S],
    root: &Path,
    inputs: &Inputs,
    cache: &FileCache,
    kept_as: &str,
) -> Result<Checked, EvalError> {
    let mut checked = Checked::default();
    if checks.is_empty() {
        return Ok(checked);
    }
    let kept: Arc<Kept> = cache.kept(kept_as).unwrap_or_default();
    let keys = checks.keys();
    let found: Vec<(Vec<Vec<Answer>>, bool)> = sources
        .par_iter()
        .map(|source| {
            let reused = kept
                .get(source.name())
                .and_then(|file| file.answers(source.digest(), keys));
            let (answers, computed) = if let Some(answers) = reused {
                (answers, false)
            } else {
                let answers = match source.numbered(root, inputs) {
                    Some((numbered, definitions)) => {
                        checks.check_numbered(numbered, source.name(), definitions)?
                    }
                    None => checks.check(&source.facts())?,
                };
                (answers, true)
            };
            checks.report_file(&answers);
            Ok((answers, computed))
        })
        .collect::<Result<_, EvalError>>()?;
    let checked_now = found.iter().any(|(_, now)| *now);
    if checked_now || kept.len() != sources.len() {
        let keep: Kept = sources
            .iter()
            .zip(&found)
            .map(|(source, (answers, _))| {
                let found = keys
                    .iter()
                    .zip(answers)
                    .map(|(key, answers)| (key.clone(), files::encode(answers)))
                    .collect();
                let file = KeptFile {
                    digest: source.digest(),
                    found,
                };
                (source.name().to_owned(), file)
            })
            .collect();
        cache.keep(kept_as, keep);
    }
    for (answers, _) in found {
        checked.add(checks, answers);
    }
    checked.took = checks.took();
    Ok(checked)
}
