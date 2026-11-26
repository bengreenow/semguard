//! anvil's Rust frontend: a Cargo workspace to a [`Graph`] and the `rust:*` facts
//! (RFD0001, "Extracting Rust").
//!
//! - [`workspace`]: the packages, their targets and dependencies, from the manifests.
//! - [`extract`]: one file to a [`summary::FileSummary`], with `syn`; cached by content.
//! - [`resolve`]: the summaries to a graph, resolving every path through the module system.
//!
//! Resolution is syntactic: method calls, macro expansions and `cfg` are approximated as the
//! RFD describes.

mod body;
pub mod comments;
pub mod extract;
pub mod resolve;
pub use resolve::MethodCallSite;
mod style;
pub mod summary;
mod syntax;
pub mod workspace;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anvil_cache::Inputs;
use anvil_cache::{FileCache, Found};
use anvil_graph::{FactSet, FactValue, Graph};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::resolve::{CrateSpec, Instance, LoadedFile, Tree};
use crate::summary::{FileSummary, ItemIx, ItemKind, Scope};
use crate::workspace::{TargetKind, Workspace, WorkspaceError};

/// The extractor's name and version, for [`anvil_cache::extractor_key`].
pub const EXTRACTOR: (&str, u32) = ("rust-syn", summary::VERSION);

/// A Rust file's syntax: its comments (RFD0008). As TypeScript's syntax (RFD0005), it
/// means nothing outside its file, so it's never the project's: a rule that reads it is
/// checked one file at a time, over that file's syntax alone.
pub const SYNTAX: &[&str] = &[
    "rust:comment",
    "rust:comment_word",
    "rust:comment_code_word",
];

/// Whether `relation` is a file's syntax ([`SYNTAX`]).
#[must_use]
pub fn is_syntax(relation: &str) -> bool {
    SYNTAX.contains(&relation)
}

/// The syntax facts of the file at `path` (relative to the project root) that `summary`
/// summarizes.
#[must_use]
pub fn syntax_facts(path: &str, summary: &FileSummary) -> FactSet {
    comments::facts(path, &summary.comments)
}

/// [`EXTRACTOR`] as [`anvil_cache::extractor_key`] has it: what's kept of a file's syntax
/// is kept under it.
#[must_use]
pub fn extractor_key() -> String {
    anvil_cache::extractor_key(EXTRACTOR.0, EXTRACTOR.1)
}

/// Which of [`RELATIONS`] an analysis writes as facts. The graph is the same whatever is
/// wanted, and so is every relation that is: one not wanted is only left out.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    /// `None` for every relation.
    only: Option<rustc_hash::FxHashSet<&'static str>>,
}

impl Wanted {
    /// Every relation.
    #[must_use]
    pub fn all() -> Self {
        Self { only: None }
    }

    /// The relations `read`.
    #[must_use]
    pub fn only(read: impl Fn(&str) -> bool) -> Self {
        let only = RELATIONS
            .iter()
            .map(|(relation, _)| *relation)
            .filter(|relation| read(relation))
            .collect();
        Self { only: Some(only) }
    }

    #[must_use]
    pub fn wants(&self, relation: &str) -> bool {
        self.only
            .as_ref()
            .is_none_or(|only| only.contains(relation))
    }

    /// Whether any of `relations` is wanted.
    #[must_use]
    pub fn any(&self, relations: &[&str]) -> bool {
        relations.iter().any(|relation| self.wants(relation))
    }
}

/// The relations only Rust has, and their arities (RFD0001, "The Rust relations").
pub const RELATIONS: &[(&str, usize)] = &[
    ("rust:crate", 3),
    ("rust:visibility", 2),
    ("rust:trait_impl", 3),
    ("rust:inherent_impl", 2),
    ("rust:impl_count", 2),
    ("rust:attribute", 2),
    ("rust:derive", 2),
    ("rust:test_only", 1),
    ("rust:unsafe", 1),
    ("rust:method_call", 4),
    ("rust:unresolved", 4),
    ("rust:parse_error", 2),
    ("rust:lines", 2),
    ("rust:params", 2),
    ("rust:param", 4),
    ("rust:returns", 2),
    ("rust:nesting", 2),
    ("rust:body_hash", 2),
    ("rust:body_shape", 2),
    ("rust:forwards", 2),
    ("rust:delegates", 2),
    ("rust:field", 4),
    ("rust:literal", 5),
    ("rust:syntax", 4),
    ("rust:comment", 5),
    ("rust:comment_word", 2),
    ("rust:comment_code_word", 2),
    ("cargo:package", 2),
    ("cargo:dependency", 4),
];

/// A project's graph and its Rust facts.
#[derive(Debug)]
pub struct Analysis {
    pub graph: Graph,
    pub facts: FactSet,
    /// Each `rust:method_call`, with its column.
    pub method_calls: Vec<MethodCallSite>,
    /// Every module file, with its summary: what its syntax is made of.
    pub sources: Vec<LoadedFile>,
    pub files: FileStats,
    /// How many module files' references were replayed from the last run, not resolved.
    pub replayed: usize,
    pub stages: Stages,
}

/// What the cache keeps of the last run's resolution, per worktree.
const RESOLUTIONS: &str = "resolutions";

/// How long each stage of [`analyze`] took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stages {
    /// Reading the workspace's manifests.
    pub workspace: Duration,
    /// Finding every module's file and its summary, from the cache or by parsing it.
    pub load: Duration,
    /// Resolving names into a graph and the `rust:*` facts.
    pub resolve: Duration,
    /// The phases of `resolve`.
    pub resolving: resolve::ResolveStages,
}

/// How each file's summary was found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileStats {
    pub by_stat: usize,
    pub by_content: usize,
    pub computed: usize,
}

impl FileStats {
    #[must_use]
    pub const fn total(&self) -> usize {
        self.by_stat + self.by_content + self.computed
    }
}

/// The workspace's packages, where they are, and what they depend on.
fn cargo_facts(root: &Path, workspace: &Workspace, facts: &mut FactSet) {
    for package in &workspace.packages {
        let name: FactValue = package.name.as_str().into();
        let dir = package.dir.strip_prefix(root).unwrap_or(&package.dir);
        let dir = if dir.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            dir.to_string_lossy().into_owned()
        };
        facts.insert("cargo:package", vec![name.clone(), dir.as_str().into()]);
        for dependency in &package.dependencies {
            facts.insert(
                "cargo:dependency",
                vec![
                    name.clone(),
                    dependency.name.as_str().into(),
                    dependency.kind.as_str().into(),
                    dependency.source.as_str().into(),
                ],
            );
        }
    }
}

/// Every module file of the Cargo workspace at `root`, with its summary, from `cache` or
/// by parsing it: what its syntax is made of, without resolving anything.
///
/// # Errors
/// If a manifest can't be read or parsed.
pub fn sources(
    root: &Path,
    cache: &FileCache,
    excluded: &(dyn Fn(&str) -> bool + Sync),
    inputs: &Inputs,
) -> Result<Vec<LoadedFile>, WorkspaceError> {
    let workspace = Workspace::discover(root, excluded, inputs)?;
    let mut loader = Loader {
        root,
        cache,
        excluded,
        inputs,
        files: Vec::new(),
        by_path: FxHashMap::default(),
        stats: FileStats::default(),
    };
    Ok(loader.tree(&workspace).files)
}

/// Analyzes the Cargo workspace at `root`. Paths `excluded` (relative to `root`) are left
/// out: a member package, or a module's file.
///
/// # Errors
/// If a manifest can't be read or parsed.
pub fn analyze(
    root: &Path,
    cache: &FileCache,
    excluded: &(dyn Fn(&str) -> bool + Sync),
    inputs: &Inputs,
    wanted: &Wanted,
) -> Result<Analysis, WorkspaceError> {
    let started = Instant::now();
    let workspace = Workspace::discover(root, excluded, inputs)?;
    let workspace_took = started.elapsed();
    let started = Instant::now();
    let mut loader = Loader {
        root,
        cache,
        excluded,
        inputs,
        files: Vec::new(),
        by_path: FxHashMap::default(),
        stats: FileStats::default(),
    };
    let tree = loader.tree(&workspace);
    let load = started.elapsed();
    let started = Instant::now();
    let previous: resolve::Resolutions = cache.kept(RESOLUTIONS).unwrap_or_default();
    let mut resolved = resolve::resolve(&tree, &previous, wanted);
    let unchanged = resolved.resolutions.len() == previous.len()
        && resolved
            .resolutions
            .keys()
            .all(|key| previous.contains_key(key));
    if !unchanged {
        cache.keep(RESOLUTIONS, &resolved.resolutions);
    }
    cargo_facts(root, &workspace, &mut resolved.facts);
    let sources = tree.files.clone();
    // Freeing every file's summary, one allocation at a time, was 4% of a cached check;
    // nothing waits for it.
    std::thread::spawn(move || drop(tree));
    Ok(Analysis {
        graph: resolved.graph,
        facts: resolved.facts,
        method_calls: resolved.method_calls,
        sources,
        files: loader.stats,
        replayed: resolved.replayed,
        stages: Stages {
            workspace: workspace_took,
            load,
            resolve: started.elapsed(),
            resolving: resolved.stages,
        },
    })
}

struct Loader<'a> {
    root: &'a Path,
    cache: &'a FileCache,
    excluded: &'a (dyn Fn(&str) -> bool + Sync),
    inputs: &'a Inputs,
    files: Vec<LoadedFile>,
    by_path: FxHashMap<PathBuf, Option<usize>>,
    stats: FileStats,
}

/// A file's summary, and whether the cache had it.
struct Summarized {
    /// The file's path relative to the project root.
    rel: String,
    summary: FileSummary,
    how: Found,
    digest: anvil_cache::Digest,
}

/// A module file to instantiate: who declares it, in which crate, and where it is.
struct Pending {
    declared_by: Option<(usize, ItemIx)>,
    krate: usize,
    path: PathBuf,
    /// Whether its own `mod` declarations are relative to its directory (a crate root,
    /// a `mod.rs`, or a file loaded by `#[path]`), not to a directory named after it.
    is_mod_rs: bool,
}

impl Loader<'_> {
    fn tree(&mut self, workspace: &Workspace) -> Tree {
        let crates = crate_specs(workspace);
        let mut tree = Tree::default();
        let mut pending: Vec<Pending> = Vec::new();
        for (krate, (_, root)) in crates.iter().enumerate() {
            pending.push(Pending {
                declared_by: None,
                krate,
                path: root.clone(),
                is_mod_rs: true,
            });
        }
        tree.crates = crates.into_iter().map(|(spec, _)| spec).collect();

        let mut instantiated: FxHashSet<(usize, PathBuf)> = FxHashSet::default();
        while !pending.is_empty() {
            self.load(pending.iter().map(|p| &p.path));
            let mut next = Vec::new();
            for p in pending {
                let file = self.by_path.get(&p.path).copied().flatten();
                let Some(file) = file.filter(|_| instantiated.insert((p.krate, p.path.clone())))
                else {
                    if let Some(declared_by) = p.declared_by {
                        tree.missing.push(declared_by);
                    }
                    continue;
                };
                let instance = tree.instances.len();
                tree.instances.push(Instance {
                    file,
                    krate: p.krate,
                    declared_by: p.declared_by,
                });
                if let Some(declared_by) = p.declared_by {
                    tree.children.insert(declared_by, instance);
                }
                let summary = Arc::clone(&self.files[file].summary);
                for (ix, item) in summary.items.iter().enumerate() {
                    let ItemKind::FileModule { path: attr } = &item.kind else {
                        continue;
                    };
                    let ix = ItemIx::try_from(ix).expect("fewer than 2^32 items");
                    let candidates = module_candidates(&p.path, p.is_mod_rs, &summary, ix);
                    let found = candidates
                        .into_iter()
                        .find(|candidate| self.includes(candidate));
                    match found {
                        Some(path) => {
                            let is_mod_rs = attr.is_some()
                                || path.file_name().is_some_and(|name| name == "mod.rs");
                            next.push(Pending {
                                declared_by: Some((instance, ix)),
                                krate: p.krate,
                                path,
                                is_mod_rs,
                            });
                        }
                        None => tree.missing.push((instance, ix)),
                    }
                }
            }
            pending = next;
        }
        tree.files = std::mem::take(&mut self.files);
        tree
    }

    fn relative(&self, path: &Path) -> Option<String> {
        path.strip_prefix(self.root)
            .ok()
            .map(|rel| rel.to_string_lossy().replace('\\', "/"))
    }

    /// Whether `path` is a file of the project that isn't excluded.
    fn includes(&self, path: &Path) -> bool {
        self.relative(path)
            .is_some_and(|rel| !(self.excluded)(&rel))
            && self.inputs.is_file(path)
    }

    /// Loads the files not loaded yet, in parallel.
    fn load<'p>(&mut self, paths: impl Iterator<Item = &'p PathBuf>) {
        let mut new: Vec<PathBuf> = paths
            .filter(|path| !self.by_path.contains_key(*path))
            .cloned()
            .collect();
        new.sort();
        new.dedup();
        let loaded: Vec<(PathBuf, Option<Summarized>)> = new
            .into_par_iter()
            .map(|path| {
                let found = self.relative(&path).and_then(|rel| {
                    let loaded = self
                        .cache
                        .load(&rel, &path, self.inputs, extract::summarize)
                        .ok()?;
                    Some(Summarized {
                        rel,
                        summary: loaded.value,
                        how: loaded.found,
                        digest: loaded.digest,
                    })
                });
                (path, found)
            })
            .collect();
        for (path, found) in loaded {
            let Some(Summarized {
                rel,
                summary,
                how,
                digest,
            }) = found
            else {
                self.by_path.insert(path, None);
                continue;
            };
            match how {
                Found::ByStat => self.stats.by_stat += 1,
                Found::ByContent => self.stats.by_content += 1,
                Found::Computed => self.stats.computed += 1,
            }
            self.by_path.insert(path, Some(self.files.len()));
            self.files.push(LoadedFile {
                name: rel.into(),
                summary: Arc::new(summary),
                digest,
            });
        }
    }
}

/// Where the file of `mod name;` (item `ix` of the file at `file`) may be, in order.
fn module_candidates(
    file: &Path,
    is_mod_rs: bool,
    summary: &FileSummary,
    ix: ItemIx,
) -> Vec<PathBuf> {
    let item = &summary.items[ix as usize];
    let file_dir = file.parent().unwrap_or(Path::new(""));
    let mut dir = if is_mod_rs {
        file_dir.to_path_buf()
    } else {
        file_dir.join(file.file_stem().unwrap_or_default())
    };
    let mut inline = Vec::new();
    let mut scope = item.scope;
    while let Scope::Item(parent) = scope {
        let parent = &summary.items[parent as usize];
        if parent.kind == ItemKind::InlineModule {
            inline.push(parent.name.as_str());
        }
        scope = parent.scope;
    }
    for name in inline.iter().rev() {
        dir.push(name);
    }
    match &item.kind {
        ItemKind::FileModule { path: Some(path) } if inline.is_empty() => vec![file_dir.join(path)],
        ItemKind::FileModule { path: Some(path) } => vec![dir.join(path)],
        _ => vec![
            dir.join(format!("{}.rs", item.name)),
            dir.join(&item.name).join("mod.rs"),
        ],
    }
}

/// Every target of every package as a crate, with the extern crates its code can name.
fn crate_specs(workspace: &Workspace) -> Vec<(CrateSpec, PathBuf)> {
    let mut lib_of: FxHashMap<&str, usize> = FxHashMap::default();
    let mut index = 0;
    for package in &workspace.packages {
        for target in &package.targets {
            if target.kind == TargetKind::Lib {
                lib_of.insert(package.name.as_str(), index);
            }
            index += 1;
        }
    }
    let mut specs = Vec::new();
    for package in &workspace.packages {
        for target in &package.targets {
            let mut externs: FxHashMap<String, Option<usize>> = package
                .dependencies
                .iter()
                .map(|dep| (dep.name.clone(), lib_of.get(dep.package.as_str()).copied()))
                .collect();
            if target.kind != TargetKind::Lib
                && let Some(&lib) = lib_of.get(package.name.as_str())
            {
                let lib_name = package
                    .targets
                    .iter()
                    .find(|t| t.kind == TargetKind::Lib)
                    .map(|t| t.name.clone());
                externs.insert(
                    lib_name.unwrap_or_else(|| package.name.replace('-', "_")),
                    Some(lib),
                );
            }
            let id = match target.kind {
                TargetKind::Lib => target.name.clone(),
                kind => format!("{}:{}", kind.as_str(), target.name),
            };
            specs.push((
                CrateSpec {
                    id,
                    name: target.name.clone(),
                    package: package.name.clone(),
                    target: target.kind.as_str(),
                    externs,
                },
                target.root.clone(),
            ));
        }
    }
    specs
}
