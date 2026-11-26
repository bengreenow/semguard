//! The files of a project a frontend reads: every file under the root that a `.gitignore`
//! doesn't ignore, read through [`Inputs`], so `anvil server` sees one added, removed or
//! changed (RFD0002).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::{Inputs, Kind};

/// What a frontend looks for.
pub struct Wanted<'a> {
    /// Paths from the root that aren't looked at (the project's `exclude`s).
    pub excluded: &'a (dyn Fn(&str) -> bool + Sync),
    /// Names of directories never looked in, as `node_modules` or `.build`. Hidden entries
    /// never are.
    pub skipped: &'a dyn Fn(&str) -> bool,
    /// Each file found, by its path and its path from the root, with `/`.
    pub found: &'a mut dyn FnMut(&Path, String),
}

/// Every file under `root` that a `.gitignore` doesn't ignore, nor `wanted` excludes or
/// skips, in no order.
pub fn walk(root: &Path, inputs: &Inputs, wanted: &mut Wanted<'_>) {
    let mut pending: Vec<(PathBuf, Vec<Arc<Gitignore>>)> = vec![(root.to_path_buf(), Vec::new())];
    while let Some((dir, mut ignores)) = pending.pop() {
        let Ok(entries) = inputs.entries(&dir) else {
            continue;
        };
        if let Some(ignore) = gitignore(&dir, &entries, inputs) {
            ignores.push(Arc::new(ignore));
        }
        for (path, kind) in entries {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let is_dir = kind == Kind::Dir;
            if name.starts_with('.') || (is_dir && (wanted.skipped)(name)) {
                continue;
            }
            if ignored(&ignores, &path, is_dir) {
                continue;
            }
            let Some(relative) = relative(root, &path) else {
                continue;
            };
            if (wanted.excluded)(&relative) {
                continue;
            }
            match kind {
                Kind::Dir => pending.push((path, ignores.clone())),
                Kind::File => (wanted.found)(&path, relative),
                Kind::Missing | Kind::Other => {}
            }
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
