//! Per-file results kept by content, shared by every worktree, branch and CI run of a project,
//! and each worktree's stat index, so an unchanged file isn't even read.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use rustc_hash::FxHashMap;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::digest::Digest;
use crate::dir::CacheDir;
use crate::home::Home;
use crate::inputs::Inputs;
use crate::project::ProjectId;
use crate::stat::{Observation, Stat, Timestamp};

/// The key results of one extractor are kept under: its `name` and `version` (bumped
/// whenever what it produces changes) and anvil's version. Shared across machines, so a CI
/// run and a laptop reuse each other's results. A debug build adds its binary's size and
/// mtime: every rebuild is a new key, so a stale result is never read while developing.
#[must_use]
pub fn extractor_key(name: &str, version: u32) -> String {
    let key = format!("{name}-v{version}-{}", env!("CARGO_PKG_VERSION"));
    if cfg!(debug_assertions) {
        let build = std::env::current_exe()
            .and_then(std::fs::metadata)
            .map(|meta| Stat::of(&meta))
            .map_or_else(
                |_| "unknown".to_owned(),
                |stat| Digest::of_bytes(&postcard::to_stdvec(&stat).unwrap_or_default()).short(12),
            );
        format!("{key}-dev{build}")
    } else {
        key
    }
}

/// What one worktree knows of a file: how it was seen, and its content's digest.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Seen {
    observation: Observation,
    digest: Digest,
}

/// How a result was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// The file's `stat` was unchanged, so it wasn't read.
    ByStat,
    /// The file was read, and a result for its content was kept (by any worktree).
    ByContent,
    /// Computed.
    Computed,
}

/// A result, and how it was found.
#[derive(Debug)]
pub struct Loaded<T> {
    pub value: T,
    pub found: Found,
    /// The digest of the file's content.
    pub digest: Digest,
}

/// Per-file results of one extractor for one worktree of one project.
///
/// Never changes an answer by failing: anything unreadable is a miss, anything unwritable
/// is skipped, and a cache that can't be opened computes everything.
#[derive(Debug)]
pub struct FileCache {
    dir: Option<CacheDir>,
    extractor: String,
    tree: String,
    /// When this run started: a `stat` is trusted only if its timestamps are older than this.
    started: Timestamp,
    before: FxHashMap<String, Seen>,
    now: Mutex<FxHashMap<String, Seen>>,
}

impl FileCache {
    /// The cache of `extractor`'s results for the worktree at `root` of `project`.
    #[must_use]
    pub fn open(home: &Home, project: &ProjectId, root: &Path, extractor: &str) -> Self {
        let started = Timestamp::now();
        let dir = CacheDir::open(&home.project_cache(project));
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let tree = format!(
            "trees/{}",
            Digest::of_parts([
                canonical.as_os_str().as_encoded_bytes(),
                extractor.as_bytes()
            ])
        );
        let before = dir
            .as_ref()
            .and_then(|dir| dir.read(&tree))
            .unwrap_or_default();
        Self {
            dir,
            extractor: extractor.to_owned(),
            tree,
            started,
            before,
            now: Mutex::default(),
        }
    }

    /// A cache that keeps nothing: every result is computed.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            dir: None,
            extractor: String::new(),
            tree: String::new(),
            started: Timestamp::now(),
            before: FxHashMap::default(),
            now: Mutex::default(),
        }
    }

    /// The result for the file at `path` (named `name`, relative to the worktree's root):
    /// kept, or computed from its bytes by `compute` and kept.
    ///
    /// # Errors
    /// If the file can't be read.
    pub fn load<T: Serialize + DeserializeOwned>(
        &self,
        name: &str,
        path: &Path,
        inputs: &Inputs,
        compute: impl FnOnce(&[u8]) -> T,
    ) -> io::Result<Loaded<T>> {
        let stat = match std::fs::metadata(path) {
            Ok(meta) => Stat::of(&meta),
            Err(err) => {
                inputs.kind(path);
                return Err(err);
            }
        };
        if let Some(dir) = &self.dir
            && let Some(seen) = self.before.get(name)
            && seen.observation.holds_for(&stat)
            && let Some(value) = dir.read(&self.blob(seen.digest))
        {
            self.remember(name, seen.clone());
            inputs.saw_read(path, stat, seen.digest);
            return Ok(Loaded {
                value,
                found: Found::ByStat,
                digest: seen.digest,
            });
        }

        // The stat is taken before the read: a change after it shows next run.
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) => {
                inputs.kind(path);
                return Err(err);
            }
        };
        let digest = Digest::of_bytes(&bytes);
        inputs.saw_read(path, stat, digest);
        self.remember(
            name,
            Seen {
                observation: Observation::new(stat, self.started),
                digest,
            },
        );
        if let Some(dir) = &self.dir
            && let Some(value) = dir.read(&self.blob(digest))
        {
            return Ok(Loaded {
                value,
                found: Found::ByContent,
                digest,
            });
        }
        let value = compute(&bytes);
        if let Some(dir) = &self.dir {
            dir.write(&self.blob(digest), &value);
        }
        Ok(Loaded {
            value,
            found: Found::Computed,
            digest,
        })
    }

    fn remember(&self, name: &str, seen: Seen) {
        self.now
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(name.to_owned(), seen);
    }

    fn blob(&self, digest: Digest) -> String {
        let hex = digest.to_string();
        format!("files/{}/{}/{hex}", self.extractor, &hex[..2])
    }

    /// What was kept as `name` for this worktree by [`Self::keep`]: a result of the whole
    /// worktree, not of one file. `None` if nothing was, or it can't be read.
    #[must_use]
    pub fn kept<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.dir.as_ref()?.read(&format!("{}.{name}", self.tree))
    }

    /// Keeps `value` as `name` for this worktree, if the cache keeps anything.
    pub fn keep(&self, name: &str, value: &impl Serialize) {
        if let Some(dir) = &self.dir {
            dir.write(&format!("{}.{name}", self.tree), value);
        }
    }

    /// Keeps what this run saw of the worktree, if it differs from what the last run saw.
    pub fn save(&self) {
        let Some(dir) = &self.dir else { return };
        let now = self
            .now
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *now != self.before {
            dir.write(&self.tree, &*now);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn cache(home: &Path, root: &Path) -> FileCache {
        FileCache::open(
            &Home::at(home.to_path_buf()),
            &ProjectId::named("test"),
            root,
            "len-v1",
        )
    }

    fn len(cache: &FileCache, root: &Path, name: &str) -> (usize, Found) {
        let loaded = cache
            .load(name, &root.join(name), &Inputs::new(), <[u8]>::len)
            .unwrap();
        (loaded.value, loaded.found)
    }

    #[test]
    fn a_result_is_kept_by_content_across_worktrees() {
        let home = tempfile::tempdir().unwrap();
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(a.path().join("x.rs"), "fn x() {}").unwrap();
        fs::write(b.path().join("x.rs"), "fn x() {}").unwrap();

        let first = cache(home.path(), a.path());
        assert_eq!(len(&first, a.path(), "x.rs"), (9, Found::Computed));
        first.save();

        // Another worktree with the same file: read, but not computed.
        let other = cache(home.path(), b.path());
        assert_eq!(len(&other, b.path(), "x.rs"), (9, Found::ByContent));
    }

    #[test]
    fn a_changed_file_is_computed_again() {
        let home = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("x.rs"), "fn x() {}").unwrap();
        let first = cache(home.path(), root.path());
        len(&first, root.path(), "x.rs");
        first.save();

        fs::write(root.path().join("x.rs"), "fn longer() {}").unwrap();
        let second = cache(home.path(), root.path());
        assert_eq!(len(&second, root.path(), "x.rs"), (14, Found::Computed));
    }

    #[test]
    fn a_fresh_stat_is_not_trusted() {
        let home = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("x.rs"), "fn x() {}").unwrap();
        let first = cache(home.path(), root.path());
        len(&first, root.path(), "x.rs");
        first.save();

        // Written just now: within the racy window, so it's read again (and found by content).
        let second = cache(home.path(), root.path());
        assert_eq!(len(&second, root.path(), "x.rs"), (9, Found::ByContent));
    }

    #[test]
    fn a_disabled_cache_computes_everything() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("x.rs"), "fn x() {}").unwrap();
        let cache = FileCache::disabled();
        assert_eq!(len(&cache, root.path(), "x.rs"), (9, Found::Computed));
        assert_eq!(len(&cache, root.path(), "x.rs"), (9, Found::Computed));
    }
}
