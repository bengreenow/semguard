//! Which files are TypeScript or JavaScript sources of the project, and which decide
//! where their imports resolve. Read through [`Inputs`], so `anvil server` sees a file
//! added, removed or changed as it sees a Rust one (RFD0002).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anvil_cache::{Inputs, Kind};
use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

/// The extensions anvil reads as TypeScript or JavaScript.
const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// Whether `path` is a source anvil reads: by its extension, and not under
/// `node_modules`.
pub fn is_source(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
        && !under_node_modules(path)
}

/// Whether `path` decides where imports resolve: a `package.json`, `tsconfig*.json` or
/// `jsconfig.json`.
pub fn is_config(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let config = name == "package.json"
        || name == "jsconfig.json"
        || (name.starts_with("tsconfig")
            && Path::new(name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json")));
    config && !under_node_modules(path)
}

fn under_node_modules(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == "node_modules")
}

/// A project's sources and configuration files, as paths from the root with `/`, sorted.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Walk {
    pub sources: Vec<String>,
    pub configs: Vec<String>,
}

/// Every source and configuration file under `root` that a `.gitignore` doesn't ignore,
/// nor `excluded` (given paths from the root); hidden entries and `node_modules` aren't
/// looked in.
pub fn walk(root: &Path, excluded: &(dyn Fn(&str) -> bool + Sync), inputs: &Inputs) -> Walk {
    let mut found = Walk::default();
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
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if ignored(&ignores, &path, kind == Kind::Dir) {
                continue;
            }
            let Some(relative) = relative(root, &path) else {
                continue;
            };
            if excluded(&relative) {
                continue;
            }
            match kind {
                Kind::Dir => pending.push((path, ignores.clone())),
                Kind::File if is_source(&path) => found.sources.push(relative),
                Kind::File if is_config(&path) => found.configs.push(relative),
                _ => {}
            }
        }
    }
    found.sources.sort_unstable();
    found.configs.sort_unstable();
    found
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
