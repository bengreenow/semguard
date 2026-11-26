//! Rules that read Rust's syntax, its comments (RFD0008), checked one file at a time over
//! the syntax its summary has. What each finds in a file is kept by the file's path and
//! content, so a check evaluates them again only in files that changed.

use anvil_cache::{Digest, FileCache};
use anvil_rust::resolve::LoadedFile;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::evaluate::EvalError;
use crate::files::{self, Answer, Checked, FileChecks};

/// What the cache keeps of the last check's answers, per worktree.
const KEPT: &str = "rust-checked";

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

/// What `checks` find in each of `sources`: kept in `cache` if it was, else found now
/// and kept. How many files were checked now.
///
/// # Errors
/// If a rule can't be evaluated.
pub fn check(
    checks: &FileChecks<'_>,
    sources: &[LoadedFile],
    cache: &FileCache,
) -> Result<(Checked, usize), EvalError> {
    let mut checked = Checked::default();
    if checks.is_empty() {
        return Ok((checked, 0));
    }
    let kept: Kept = cache.kept(KEPT).unwrap_or_default();
    let keys = checks.keys();
    let found: Vec<(Vec<Vec<Answer>>, bool)> = sources
        .par_iter()
        .map(|source| {
            let reused = kept
                .get(source.name.as_ref())
                .and_then(|file| file.answers(source.digest, keys));
            if let Some(answers) = reused {
                return Ok((answers, false));
            }
            let facts = anvil_rust::syntax_facts(&source.name, &source.summary);
            Ok((checks.check(&facts)?, true))
        })
        .collect::<Result<_, EvalError>>()?;
    let now = found.iter().filter(|(_, now)| *now).count();
    if now > 0 || kept.len() != sources.len() {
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
                    digest: source.digest,
                    found,
                };
                (source.name.to_string(), file)
            })
            .collect();
        cache.keep(KEPT, &keep);
    }
    for (answers, _) in found {
        checked.add(checks, answers);
    }
    checked.took = checks.took();
    Ok((checked, now))
}
