//! anvil's home folder, and the only place anvil reads its environment.
//!
//! ```text
//! $ANVIL_HOME (default ~/.anvil)
//! └── cache/<project-id>/
//!     ├── files/<extractor>/<ab>/<digest>   per-file results, by content
//!     └── trees/<digest of the root path>   one worktree's stat index
//! ```

use std::path::{Path, PathBuf};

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

    /// Where a project's cache is.
    #[must_use]
    pub fn project_cache(&self, project: &crate::ProjectId) -> PathBuf {
        self.root.join("cache").join(project.as_str())
    }
}
