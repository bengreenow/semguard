//! Which build of semguard a process runs.

use std::io;
use std::path::Path;

use semguard_cache::Stat;
use serde::{Deserialize, Serialize};

/// A binary's `stat`: a binary rebuilt or reinstalled is another build, so a client never
/// asks a server that runs code older (or newer) than its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build(Stat);

impl Build {
    /// The build of the binary at `path`.
    ///
    /// # Errors
    /// If it can't be looked at.
    pub fn of(path: &Path) -> io::Result<Self> {
        Ok(Self(Stat::of(&std::fs::metadata(path)?)))
    }

    /// The build this process runs.
    ///
    /// # Errors
    /// If its binary can't be found or looked at.
    pub fn current() -> io::Result<Self> {
        Self::of(&std::env::current_exe()?)
    }
}
