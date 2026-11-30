//! The files of a project a frontend reads: every file under the root that a `.gitignore`
//! doesn't ignore, read through [`Inputs`], so `anvil server` sees one added, removed or
//! changed (RFD0002).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::{Inputs, Kind};

/// What a frontend looks for.
pub struct Wanted<'a> {
    /// Paths from the root that aren't looked at (the project's `exclude`s).
    pub excluded: &'a (dyn Fn(&str) -> bool + Sync),
    /// Names of directories never looked in, as `node_modules` or `.build`. Hidden entries
    /// never are.
    pub skipped: &'a (dyn Fn(&str) -> bool + Sync),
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
    let found = Mutex::new(Vec::new());
    let walk = Walk {
        root,
        inputs,
        wanted,
        found: &found,
    };
    rayon::scope(|scope| walk.visit(scope, root, Vec::new()));
    found.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// A walk in progress: what it looks for, and what it found so far.
#[derive(Clone, Copy)]
struct Walk<'w> {
    root: &'w Path,
    inputs: &'w Inputs,
    wanted: &'w Wanted<'w>,
    found: &'w Mutex<Vec<Walked>>,
}

impl<'w> Walk<'w> {
    /// Lists `dir`, under the `.gitignore`s around it, and goes on in each directory it
    /// has at once.
    fn visit<'s>(self, scope: &rayon::Scope<'s>, dir: &Path, mut ignores: Vec<Arc<Gitignore>>)
    where
        'w: 's,
    {
        let Ok(entries) = self.inputs.entries(dir) else {
            return;
        };
        if let Some(ignore) = gitignore(dir, &entries, self.inputs) {
            ignores.push(Arc::new(ignore));
        }
        let mut files = Vec::new();
        for (path, kind) in entries.iter() {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let is_dir = *kind == Kind::Dir;
            if name.starts_with('.') || (is_dir && (self.wanted.skipped)(name)) {
                continue;
            }
            if ignored(&ignores, path, is_dir) {
                continue;
            }
            let Some(relative) = relative(self.root, path) else {
                continue;
            };
            if (self.wanted.excluded)(&relative) {
                continue;
            }
            match kind {
                Kind::Dir => {
                    let (path, ignores) = (path.clone(), ignores.clone());
                    scope.spawn(move |scope| self.visit(scope, &path, ignores));
                }
                Kind::File => files.push(Walked {
                    path: path.clone(),
                    relative,
                }),
                Kind::Missing | Kind::Other => {}
            }
        }
        if !files.is_empty() {
            self.found
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(files);
        }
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
        for dir in ["src/gen", "src/keep", "vendor", ".hidden", "deep/a/b/c"] {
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
                "deep/a/b/c/leaf.rs",
                "main.rs",
                "src/keep/kept.rs",
                "src/keep/out.rs",
                "src/lib.rs",
            ]
        );
    }
}
