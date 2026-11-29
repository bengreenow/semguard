//! Rules that read the syntax of a language whose files are summarized (Rust's comments,
//! RFD0008; Swift's and C#, RFD0009), checked one file at a time over the syntax its
//! summary has. What each finds in a file is kept by the file's path and content, so a
//! check evaluates them again only in files that changed.

use anvil_cache::{Digest, FileCache};
use anvil_graph::FactSet;
use anvil_lang_rust::resolve::LoadedFile;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::evaluate::EvalError;
use crate::files::{self, Answer, Checked, FileChecks};

/// A summarized file: its syntax's facts come from its summary.
pub trait Summarized: Sync {
    /// Its path from the root.
    fn name(&self) -> &str;
    fn digest(&self) -> Digest;
    fn facts(&self) -> FactSet;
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
}

impl Summarized for LoadedFile {
    fn name(&self) -> &str {
        &self.name
    }

    fn digest(&self) -> Digest {
        self.digest
    }

    fn facts(&self) -> FactSet {
        anvil_lang_rust::syntax_facts(&self.name, &self.summary)
    }
}

impl<F: anvil_lang::Frontend> Summarized for anvil_lang::Source<F> {
    fn name(&self) -> &str {
        &self.name
    }

    fn digest(&self) -> Digest {
        self.digest
    }

    fn facts(&self) -> FactSet {
        anvil_lang::Source::facts(self)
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
    cache: &FileCache,
    kept_as: &str,
) -> Result<Checked, EvalError> {
    let mut checked = Checked::default();
    if checks.is_empty() {
        return Ok(checked);
    }
    let t0 = std::time::Instant::now();
    let kept: Kept = cache.kept(kept_as).unwrap_or_default();
    let t_kept = t0.elapsed();
    let keys = checks.keys();
    let found: Vec<(Vec<Vec<Answer>>, bool)> = sources
        .par_iter()
        .map(|source| {
            let reused = kept
                .get(source.name())
                .and_then(|file| file.answers(source.digest(), keys));
            if let Some(answers) = reused {
                return Ok((answers, false));
            }
            let t = std::time::Instant::now();
            let facts = source.facts();
            let tf = t.elapsed();
            let answers = checks.check(&facts)?;
            if std::env::var_os("SPIKE").is_some() {
                eprintln!(
                    "spike file {} facts {} in {:?}, rules {:?}",
                    source.name(),
                    facts.len(),
                    tf,
                    t.elapsed() - tf
                );
            }
            Ok((answers, true))
        })
        .collect::<Result<_, EvalError>>()?;
    let t_found = t0.elapsed();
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
        cache.keep(kept_as, &keep);
    }
    if std::env::var_os("SPIKE").is_some() {
        eprintln!(
            "spike files kept-read {:?} check {:?} keep-write {:?}",
            t_kept,
            t_found - t_kept,
            t0.elapsed() - t_found
        );
    }
    for (answers, _) in found {
        checked.add(checks, answers);
    }
    checked.took = checks.took();
    Ok(checked)
}
