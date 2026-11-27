//! Which files of a project are a language's, and what compiles each: its unit (a Swift
//! module, a C# project, a Python source root), which [`Frontend::unit`] says.

use std::path::{Path, PathBuf};

use anvil_cache::Inputs;
use anvil_cache::walk::{self, Wanted};
use rustc_hash::FxHashMap;

use crate::frontend::Frontend;
use crate::unit::{Place, Unit};

/// A file a frontend reads.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Its path from the root, with `/`.
    pub name: String,
    pub path: PathBuf,
    /// Its unit's index in [`Layout::units`].
    pub unit: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub units: Vec<Unit>,
    /// Sorted by name.
    pub files: Vec<SourceFile>,
}

/// `F`'s files under `root` that a `.gitignore` doesn't ignore, nor `excluded`, and
/// what compiles each.
pub fn layout<F: Frontend>(
    root: &Path,
    excluded: &(dyn Fn(&str) -> bool + Sync),
    inputs: &Inputs,
) -> Layout {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut markers: Vec<String> = Vec::new();
    let mut file = |path: &Path, name: String| {
        let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if F::is_marker(base) {
            markers.push(name.clone());
        }
        if F::reads(&name) {
            found.push((name, path.to_path_buf()));
        }
    };
    let skipped = |name: &str| F::SKIPPED.contains(&name);
    let mut wanted = Wanted {
        excluded,
        skipped: &skipped,
        found: &mut file,
    };
    walk::walk(root, inputs, &mut wanted);
    found.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    markers.sort_unstable();

    let root_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("root")
        .to_owned();
    let mut units = Units::default();
    let files = found
        .into_iter()
        .map(|(name, path)| {
            let unit = units.of(F::PREFIX, F::unit(&name, &markers, &root_name));
            SourceFile { name, path, unit }
        })
        .collect();
    Layout {
        units: units.all,
        files,
    }
}

#[derive(Default)]
struct Units {
    all: Vec<Unit>,
    by_id: FxHashMap<String, usize>,
}

impl Units {
    /// The index of the unit at `place`, added if it's new.
    fn of(&mut self, prefix: &str, place: Place) -> usize {
        let id = format!("{prefix}:{}", place.dir);
        if let Some(&ix) = self.by_id.get(&id) {
            return ix;
        }
        self.all.push(Unit {
            id: id.clone(),
            name: place.name,
            dir: place.dir,
        });
        self.by_id.insert(id, self.all.len() - 1);
        self.all.len() - 1
    }
}
