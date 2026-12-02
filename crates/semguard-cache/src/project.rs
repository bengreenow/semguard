//! Which project a checkout is, so every worktree, branch and CI checkout of it shares one cache.

use std::path::Path;
use std::process::Command;

use crate::digest::Digest;

/// A project's cache id: a name safe for a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectId(String);

impl ProjectId {
    /// The id for the project at `root`: `configured` (from `semguard.toml`) if given, else
    /// `git-` and the Git repository's root commit, the same in every clone, worktree and CI
    /// checkout; else `path-` and the digest of `root`'s canonical path.
    #[must_use]
    pub fn discover(root: &Path, configured: Option<&str>) -> Self {
        if let Some(name) = configured {
            return Self::named(name);
        }
        if let Some(commit) = root_commit(root) {
            return Self(format!("git-{commit}"));
        }
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let digest = Digest::of_bytes(canonical.as_os_str().as_encoded_bytes());
        Self(format!("path-{}", digest.short(16)))
    }

    /// `name`, with every character that isn't ASCII alphanumeric, `-`, `_` or `.` replaced by
    /// `_`, so it can't name another directory.
    #[must_use]
    pub fn named(name: &str) -> Self {
        let safe: String = name
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        let safe = if safe.trim_matches('.').is_empty() {
            "_".to_owned()
        } else {
            safe
        };
        Self(safe)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The repository's root commit: of several (merged histories), the smallest, so every
/// checkout picks the same one.
fn root_commit(root: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-list", "--max-parents=0", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| line.len() >= 16 && line.chars().all(|ch| ch.is_ascii_hexdigit()))
        .min()
        .map(|commit| commit[..16].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_configured_name_cant_leave_its_directory() {
        assert_eq!(ProjectId::named("semguard").as_str(), "semguard");
        assert_eq!(ProjectId::named("../etc/passwd").as_str(), ".._etc_passwd");
        assert_eq!(ProjectId::named("..").as_str(), "_");
    }

    #[test]
    fn a_directory_outside_git_is_named_by_its_path() {
        let tmp = tempfile::tempdir().unwrap();
        let id = ProjectId::discover(tmp.path(), None);
        assert!(id.as_str().starts_with("path-"), "{id:?}");
        assert_eq!(id, ProjectId::discover(tmp.path(), None));
    }
}
