//! The files of a project a frontend reads: every file under the root that a `.gitignore`
//! doesn't ignore, read through [`Inputs`], so `semguard server` sees one added, removed or
//! changed (RFD0002).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use rayon::iter::{IntoParallelIterator as _, ParallelIterator as _};

use crate::{Inputs, Kind};

/// What a frontend looks for.
pub struct Wanted<'a> {
    /// Paths from the root that aren't looked at (the project's `exclude`s).
    pub excluded: &'a (dyn Fn(&str) -> bool + Sync),
    /// Names of directories never looked in, as `node_modules` or `.build`. Hidden entries
    /// never are, except [`READ_HIDDEN`]'s.
    pub skipped: &'a (dyn Fn(&str) -> bool + Sync),
}

/// The hidden names a walk reads: where CI services keep their pipelines, which are a
/// project's code as much as its sources are. Every other name that starts with `.` is a
/// tool's state, an editor's, or a secret (`.git`, `.venv`, `.env`), and isn't read.
pub const READ_HIDDEN: &[&str] = &[
    ".github",
    ".gitlab-ci.yml",
    ".gitlab",
    ".circleci",
    ".buildkite",
    ".forgejo",
    ".gitea",
];

/// Whether a walk skips `name` for being hidden.
fn hidden(name: &str) -> bool {
    name.starts_with('.') && !READ_HIDDEN.contains(&name)
}

/// A file a walk found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    pub path: PathBuf,
    /// Its path from the root, with `/`.
    pub relative: String,
}

/// Every file under `root` that a `.gitignore` doesn't ignore, nor `wanted` excludes or
/// skips, in no order. Directories are listed at once: a large project has thousands.
pub fn walk(root: &Path, inputs: &Inputs, wanted: &Wanted<'_>) -> Vec<Walked> {
    let walk = Walk { inputs, wanted };
    let root = Walked {
        path: root.to_path_buf(),
        relative: String::new(),
    };
    walk.visit(&root, Vec::new())
}

/// A walk in progress: what it looks for.
#[derive(Clone, Copy)]
struct Walk<'w> {
    inputs: &'w Inputs,
    wanted: &'w Wanted<'w>,
}

impl Walk<'_> {
    /// The files under `dir`, under the `.gitignore`s around it. Each directory it has is
    /// walked at once, and gives back what it found: none waits on another to add to a
    /// list they share.
    fn visit(self, dir: &Walked, mut ignores: Vec<Arc<Gitignore>>) -> Vec<Walked> {
        let Ok(entries) = self.inputs.entries(&dir.path) else {
            return Vec::new();
        };
        if let Some(ignore) = gitignore(&dir.path, &entries, self.inputs) {
            ignores.push(Arc::new(ignore));
        }
        let (mut files, mut dirs) = (Vec::new(), Vec::new());
        for (path, kind) in entries.iter() {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let is_dir = *kind == Kind::Dir;
            if hidden(name) || (is_dir && (self.wanted.skipped)(name)) {
                continue;
            }
            if ignored(&ignores, path, is_dir) {
                continue;
            }
            // An entry's name has no `/`: its path from the root is its directory's, then it.
            let relative = if dir.relative.is_empty() {
                name.to_owned()
            } else {
                format!("{}/{name}", dir.relative)
            };
            if (self.wanted.excluded)(&relative) {
                continue;
            }
            let walked = Walked {
                path: path.clone(),
                relative,
            };
            match kind {
                Kind::Dir => dirs.push(walked),
                Kind::File => files.push(walked),
                Kind::Missing | Kind::Other => {}
            }
        }
        let below = dirs
            .into_par_iter()
            .map(|dir| self.visit(&dir, ignores.clone()))
            .reduce(Vec::new, |mut found, mut more| {
                found.append(&mut more);
                found
            });
        files.extend(below);
        files
    }
}

/// The `.gitignore` of `dir`, if it has one.
fn gitignore(dir: &Path, entries: &[(PathBuf, Kind)], inputs: &Inputs) -> Option<Gitignore> {
    let path = dir.join(".gitignore");
    entries
        .iter()
        .any(|(entry, kind)| *entry == path && *kind == Kind::File)
        .then_some(())?;
    let text = inputs.read_to_string(&path).ok()?;
    let mut builder = GitignoreBuilder::new(dir);
    for line in text.lines() {
        // A line that doesn't parse ignores nothing, as in git.
        let _ = builder.add_line(Some(path.clone()), line);
    }
    builder.build().ok()
}

/// Whether the innermost `.gitignore` that says anything about `path` ignores it.
fn ignored(ignores: &[Arc<Gitignore>], path: &Path, is_dir: bool) -> bool {
    for ignore in ignores.iter().rev() {
        match ignore.matched(path, is_dir) {
            Match::Ignore(_) => return true,
            Match::Whitelist(_) => return false,
            Match::None => {}
        }
    }
    false
}

/// `path` from `root`, with `/`.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path
        .strip_prefix(root)
        .ok()?
        .iter()
        .map(|part| part.to_str())
        .collect();
    Some(parts?.join("/"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn files(root: &Path, wanted: &Wanted<'_>) -> Vec<String> {
        let mut found: Vec<String> = walk(root, &Inputs::new(), wanted)
            .into_iter()
            .map(|file| file.relative)
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn a_walk_finds_what_no_gitignore_excludes_or_skips() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for dir in [
            "src/gen",
            "src/keep",
            "vendor",
            ".hidden",
            "deep/a/b/c",
            ".github/workflows",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "main.rs",
            "src/lib.rs",
            "src/gen/out.rs",
            "src/keep/out.rs",
            "src/keep/kept.rs",
            "vendor/dep.rs",
            ".hidden/secret.rs",
            "deep/a/b/c/leaf.rs",
            "deep/a/b/skip.rs",
            ".env",
            ".github/workflows/ci.yml",
            ".gitlab-ci.yml",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        fs::write(root.join(".gitignore"), "out.rs\n").unwrap();
        // The innermost `.gitignore` that says anything about a file decides.
        fs::write(root.join("src/keep/.gitignore"), "!out.rs\n").unwrap();
        let wanted = Wanted {
            excluded: &|path| path.ends_with("skip.rs"),
            skipped: &|name| name == "vendor",
        };
        assert_eq!(
            files(root, &wanted),
            [
                ".github/workflows/ci.yml",
                ".gitlab-ci.yml",
                "deep/a/b/c/leaf.rs",
                "main.rs",
                "src/keep/kept.rs",
                "src/keep/out.rs",
                "src/lib.rs",
            ]
        );
    }
}
