//! A base revision's tree, for checks that compare against it: extracted once per commit
//! with `git archive` (which reads the repository and writes nothing to it), and kept.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::home::Home;

/// A base revision, extracted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    /// The revision as asked for (`main`, `HEAD~3`).
    pub revision: String,
    /// The commit it named.
    pub commit: String,
    /// The project's root in the extracted tree.
    pub root: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum BaseError {
    #[error("`{revision}` isn't a commit of the repository at {root}: {message}")]
    Revision {
        revision: String,
        root: PathBuf,
        message: String,
    },
    #[error("running git: {0}")]
    Git(io::Error),
    #[error("extracting {commit} into {dir}: {message}")]
    Extract {
        commit: String,
        dir: PathBuf,
        message: String,
    },
}

/// The marker written once a tree is extracted whole.
const COMPLETE: &str = ".anvil-base";

/// The tree of `revision` of the repository at `root`, extracted under the anvil home's
/// `bases/`, or kept from an earlier check: a commit's tree never changes.
///
/// # Errors
/// If `revision` isn't a commit, or its tree can't be extracted.
pub fn checkout(home: &Home, root: &Path, revision: &str) -> Result<Base, BaseError> {
    let not_a_commit = |message: String| BaseError::Revision {
        revision: revision.to_owned(),
        root: root.to_path_buf(),
        message,
    };
    let commit = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ],
    )
    .map_err(BaseError::Git)?
    .map_err(not_a_commit)?;
    // The project may be a directory of the repository, and `git archive` run in one
    // archives only it: archive from the top, and find the project under it.
    let top = git(root, &["rev-parse", "--show-toplevel"])
        .map_err(BaseError::Git)?
        .map_err(not_a_commit)?;
    let prefix = git(root, &["rev-parse", "--show-prefix"])
        .map_err(BaseError::Git)?
        .map_err(not_a_commit)?;
    let dir = home.root().join("bases").join(&commit);
    let base = Base {
        revision: revision.to_owned(),
        root: dir.join(&prefix),
        commit: commit.clone(),
    };
    if dir.join(COMPLETE).is_file() {
        return Ok(base);
    }
    let failed = |message: String| BaseError::Extract {
        commit: commit.clone(),
        dir: dir.clone(),
        message,
    };
    let partial = dir.with_extension(format!("partial-{}", std::process::id()));
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial).map_err(|err| failed(err.to_string()))?;
    extract(Path::new(&top), &commit, &partial).map_err(failed)?;
    fs::write(partial.join(COMPLETE), &commit).map_err(|err| failed(err.to_string()))?;
    // Another check may have extracted it meanwhile: either tree is the commit's.
    if fs::rename(&partial, &dir).is_err() {
        let _ = fs::remove_dir_all(&partial);
        if !dir.join(COMPLETE).is_file() {
            return Err(failed(
                "couldn't move the extracted tree into place".to_owned(),
            ));
        }
    }
    Ok(base)
}

/// Runs git in `root`: its trimmed stdout, or its stderr if it failed.
fn git(root: &Path, args: &[&str]) -> io::Result<Result<String, String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).trim().to_owned();
    Ok(if output.status.success() {
        Ok(text(output.stdout))
    } else {
        Err(text(output.stderr))
    })
}

/// `git archive <commit> | tar -x -C <into>`, run at the repository's `top`.
fn extract(top: &Path, commit: &str, into: &Path) -> Result<(), String> {
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(top)
        .args(["archive", "--format=tar", commit])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("running git archive: {err}"))?;
    let stdout = archive.stdout.take().expect("piped");
    let untar = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(into)
        .stdin(stdout)
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| format!("running tar: {err}"))?;
    let archived = archive
        .wait_with_output()
        .map_err(|err| format!("running git archive: {err}"))?;
    if !archived.status.success() {
        return Err(format!(
            "git archive: {}",
            String::from_utf8_lossy(&archived.stderr).trim()
        ));
    }
    if !untar.status.success() {
        return Err(format!(
            "tar: {}",
            String::from_utf8_lossy(&untar.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn repository() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join("app/src")).unwrap();
        run(&repo, &["init", "-q"]);
        run(&repo, &["config", "user.email", "a@b.c"]);
        run(&repo, &["config", "user.name", "a"]);
        fs::write(repo.join("app/src/lib.rs"), "pub fn one() {}\n").unwrap();
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-q", "-m", "one"]);
        fs::write(repo.join("app/src/lib.rs"), "pub fn two() {}\n").unwrap();
        run(&repo, &["commit", "-q", "-am", "two"]);
        tmp
    }

    #[test]
    fn a_revision_is_extracted_once_and_where_the_project_is() {
        let tmp = repository();
        let home = Home::at(tmp.path().join("home"));
        let project = tmp.path().join("repo/app");
        let base = checkout(&home, &project, "HEAD~1").unwrap();
        assert_eq!(base.revision, "HEAD~1");
        assert_eq!(base.commit.len(), 40);
        assert_eq!(
            fs::read_to_string(base.root.join("src/lib.rs")).unwrap(),
            "pub fn one() {}\n"
        );
        // A second checkout finds it.
        fs::write(base.root.join("src/lib.rs"), "kept").unwrap();
        let again = checkout(&home, &project, "HEAD~1").unwrap();
        assert_eq!(
            fs::read_to_string(again.root.join("src/lib.rs")).unwrap(),
            "kept"
        );
    }

    #[test]
    fn a_name_that_is_no_commit_is_an_error() {
        let tmp = repository();
        let home = Home::at(tmp.path().join("home"));
        let err = checkout(&home, &tmp.path().join("repo"), "no-such-branch").unwrap_err();
        assert!(matches!(err, BaseError::Revision { .. }), "{err}");
    }
}
