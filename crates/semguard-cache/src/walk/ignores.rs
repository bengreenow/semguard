//! The same stack of .gitignore files for directory walks and Cargo's named paths.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use rustc_hash::FxHashMap;

use crate::{Inputs, Kind};

/// An inner rule takes precedence. Clones share the compiled matchers.
#[derive(Debug, Clone, Default)]
pub(super) struct Rules(Option<Arc<Level>>);

#[derive(Debug)]
struct Level {
    local: Gitignore,
    outer: Rules,
}

impl Rules {
    /// When the check starts in a repository subdirectory, inherit rules down from the
    /// nearest .git marker (also a file for linked worktrees), never from above it.
    pub(super) fn inherited(root: &Path, inputs: &Inputs) -> Option<Self> {
        let mut below = Vec::new();
        for dir in root.ancestors() {
            if matches!(inputs.kind(&dir.join(".git")), Kind::File | Kind::Dir) {
                let mut rules = Self::default();
                let mut parent = dir;
                for child in below.into_iter().rev() {
                    rules.load(parent, inputs);
                    if rules.matches(child, true) {
                        return None;
                    }
                    parent = child;
                }
                return Some(rules);
            }
            below.push(dir);
        }
        Some(Self::default())
    }

    pub(super) fn enter(&mut self, dir: &Path, entries: &[(PathBuf, Kind)], inputs: &Inputs) {
        // As in Git, a symlink named .gitignore isn't an ignore file.
        let path = dir.join(".gitignore");
        if !entries
            .iter()
            .any(|(entry, kind)| entry == &path && *kind == Kind::File)
        {
            return;
        }
        let Ok(text) = inputs.read_to_string(&path) else {
            return;
        };
        let mut builder = GitignoreBuilder::new(dir);
        // Git accepts a UTF-8 byte-order mark at the start of the file.
        for line in text.trim_start_matches('\u{feff}').lines() {
            let _ = builder.add_line(Some(path.clone()), line);
        }
        if let Ok(ignore) = builder.build() {
            let outer = std::mem::take(self);
            self.0 = Some(Arc::new(Level {
                local: ignore,
                outer,
            }));
        }
    }

    fn load(&mut self, dir: &Path, inputs: &Inputs) {
        // Record absent ignore files too: creating one invalidates a kept report.
        if inputs.is_file(&dir.join(".gitignore"))
            && let Ok(entries) = inputs.entries(dir)
        {
            self.enter(dir, &entries, inputs);
        }
    }

    pub(super) fn matches(&self, path: &Path, is_dir: bool) -> bool {
        let mut at = self.0.as_deref();
        while let Some(level) = at {
            match level.local.matched(path, is_dir) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => at = level.outer.0.as_deref(),
            }
        }
        false
    }
}

/// Lazy ignore lookup for frontends that follow module declarations rather than walking.
/// An excluded directory has no rules: a child cannot re-include itself.
#[derive(Debug)]
pub struct IgnoreFiles<'a> {
    root: &'a Path,
    inputs: &'a Inputs,
    dirs: Mutex<FxHashMap<PathBuf, Option<Rules>>>,
}

impl<'a> IgnoreFiles<'a> {
    #[must_use]
    pub fn new(root: &'a Path, inputs: &'a Inputs) -> Self {
        Self {
            root,
            inputs,
            dirs: Mutex::default(),
        }
    }

    #[must_use]
    pub fn excludes(&self, relative: &str, kind: Kind) -> bool {
        let mut path = self.root.to_path_buf();
        for part in Path::new(relative).components() {
            match part {
                Component::Normal(name) => path.push(name),
                Component::CurDir => {}
                Component::ParentDir if path != self.root => {
                    path.pop();
                }
                _ => return true,
            }
        }
        let mut dirs = self.dirs.lock().unwrap_or_else(PoisonError::into_inner);
        if path == self.root {
            return self.rules(self.root, &mut dirs).is_none();
        }
        path.parent()
            .and_then(|dir| self.rules(dir, &mut dirs))
            .is_none_or(|rules| rules.matches(&path, kind == Kind::Dir))
    }

    fn rules(&self, dir: &Path, dirs: &mut FxHashMap<PathBuf, Option<Rules>>) -> Option<Rules> {
        if let Some(cached) = dirs.get(dir) {
            return cached.clone();
        }
        let inherited = if dir == self.root {
            Rules::inherited(dir, self.inputs)
        } else {
            self.rules(dir.parent()?, dirs)
                .filter(|rules| !rules.matches(dir, true))
        };
        let rules = inherited.map(|mut rules| {
            rules.load(dir, self.inputs);
            rules
        });
        dirs.insert(dir.to_owned(), rules.clone());
        rules
    }
}
