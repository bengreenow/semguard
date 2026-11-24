//! anvil's home folder, and the only place anvil reads its environment.
//!
//! ```text
//! $ANVIL_HOME (default ~/.anvil)
//! ├── roots/<digest of the root path>       a checkout's project id
//! └── cache/<project-id>/
//!     ├── files/<extractor>/<ab>/<digest>   per-file results, by content
//!     └── trees/<digest of the root path>   one worktree's stat index
//! ```

use std::path::{Path, PathBuf};

use crate::digest::Digest;
use crate::dir::CacheDir;
use crate::project::ProjectId;

/// Where anvil keeps its files.
#[derive(Debug, Clone)]
pub struct Home {
    root: PathBuf,
}

impl Home {
    /// `$ANVIL_HOME`, or `~/.anvil`; `None` if neither it nor `HOME` is set.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        if let Some(root) = std::env::var_os("ANVIL_HOME") {
            return Some(Self::at(PathBuf::from(root)));
        }
        let home = std::env::var_os("HOME")?;
        Some(Self::at(PathBuf::from(home).join(".anvil")))
    }

    #[must_use]
    pub const fn at(root: PathBuf) -> Self {
        Self { root }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The id of the project at `root`: [`ProjectId::discover`], remembered by `root`'s
    /// canonical path, so a check doesn't walk the repository's history every time (25 ms
    /// for 22 thousand commits).
    ///
    /// A remembered id goes stale only if the root commit is rewritten, or a directory
    /// checked before becomes a repository. It still names a cache whose results are keyed
    /// by content, so a stale id costs sharing, never a wrong result.
    #[must_use]
    pub fn project_id(&self, root: &Path, configured: Option<&str>) -> ProjectId {
        if let Some(name) = configured {
            return ProjectId::named(name);
        }
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let key = Digest::of_bytes(canonical.as_os_str().as_encoded_bytes()).short(16);
        let dir = CacheDir::open(&self.root.join("roots"));
        if let Some(stored) = dir.as_ref().and_then(|dir| dir.read::<String>(&key)) {
            return ProjectId::named(&stored);
        }
        let id = ProjectId::discover(root, None);
        if let Some(dir) = &dir {
            dir.write(&key, &id.as_str());
        }
        id
    }

    /// Where a project's cache is.
    #[must_use]
    pub fn project_cache(&self, project: &ProjectId) -> PathBuf {
        self.root.join("cache").join(project.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_id_is_remembered_by_its_root() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("home"));
        let root = tmp.path().join("project");
        std::fs::create_dir(&root).unwrap();
        let first = home.project_id(&root, None);
        assert_eq!(first, ProjectId::discover(&root, None));
        assert!(
            home.root()
                .join("roots")
                .read_dir()
                .unwrap()
                .next()
                .is_some()
        );
        assert_eq!(home.project_id(&root, None), first);
        assert_eq!(home.project_id(&root, Some("x")).as_str(), "x");
    }
}
