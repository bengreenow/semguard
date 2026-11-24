//! A Cargo workspace: its packages, their targets (each a crate) and their dependencies,
//! read from the manifests and Cargo's conventions, without running Cargo.

use std::path::{Path, PathBuf};

use toml::Table;

/// A manifest anvil couldn't read.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("reading {path}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("parsing {path}")]
    Parse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("{path} has a package without a name")]
    Unnamed { path: PathBuf },
}

/// The packages of the workspace rooted at a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub packages: Vec<Package>,
}

/// One package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    /// The directory of its manifest, absolute.
    pub dir: PathBuf,
    pub targets: Vec<Target>,
    pub dependencies: Vec<Dependency>,
}

/// A package's target: one crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub kind: TargetKind,
    /// The crate's name, as code names it (`-` replaced by `_`).
    pub name: String,
    /// Its root file, absolute.
    pub root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetKind {
    Lib,
    Bin,
    Test,
    Example,
    Bench,
}

impl TargetKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lib => "lib",
            Self::Bin => "bin",
            Self::Test => "test",
            Self::Example => "example",
            Self::Bench => "bench",
        }
    }
}

/// A dependency, as its dependents' code names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The extern crate name (`-` replaced by `_`), after any rename.
    pub name: String,
    /// The package it is.
    pub package: String,
}

impl Workspace {
    /// The workspace at `root`: its `Cargo.toml`'s members (globs expanded) and its own
    /// package, if any. Members whose manifest is `excluded` (given its path relative to
    /// `root`, `crates/fixture/Cargo.toml`) are left out. A directory without a `Cargo.toml`
    /// is an empty workspace.
    ///
    /// # Errors
    /// If a manifest can't be read or parsed.
    pub fn discover(root: &Path, excluded: &dyn Fn(&str) -> bool) -> Result<Self, WorkspaceError> {
        let manifest_path = root.join("Cargo.toml");
        if !manifest_path.is_file() {
            return Ok(Self {
                packages: Vec::new(),
            });
        }
        let manifest = read_manifest(&manifest_path)?;
        let mut dirs = Vec::new();
        if manifest.contains_key("package") {
            dirs.push(root.to_path_buf());
        }
        if let Some(workspace) = manifest.get("workspace").and_then(toml::Value::as_table) {
            dirs.extend(members(root, workspace));
        }
        dirs.sort();
        dirs.dedup();

        let mut packages = Vec::new();
        for dir in dirs {
            let relative = dir
                .strip_prefix(root)
                .unwrap_or(&dir)
                .to_string_lossy()
                .into_owned();
            if !relative.is_empty() && excluded(&relative) {
                continue;
            }
            let path = dir.join("Cargo.toml");
            let manifest = if dir == root {
                manifest.clone()
            } else {
                read_manifest(&path)?
            };
            packages.push(Package::from_manifest(&dir, &path, &manifest)?);
        }
        Ok(Self { packages })
    }
}

fn read_manifest(path: &Path) -> Result<Table, WorkspaceError> {
    let text = std::fs::read_to_string(path).map_err(|source| WorkspaceError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    text.parse::<Table>()
        .map_err(|source| WorkspaceError::Parse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
}

/// The member directories of a `[workspace]`: its `members` globs, minus its `exclude`.
fn members(root: &Path, workspace: &Table) -> Vec<PathBuf> {
    let strings = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(toml::Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
    };
    let exclude: Vec<PathBuf> = strings("exclude")
        .iter()
        .map(|path| root.join(path))
        .collect();
    let mut dirs = Vec::new();
    for pattern in strings("members") {
        let full = root.join(&pattern);
        let Ok(paths) = glob::glob(&full.to_string_lossy()) else {
            continue;
        };
        for dir in paths.flatten() {
            if dir.join("Cargo.toml").is_file() && !exclude.iter().any(|ex| dir.starts_with(ex)) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

impl Package {
    fn from_manifest(dir: &Path, path: &Path, manifest: &Table) -> Result<Self, WorkspaceError> {
        let package = manifest.get("package").and_then(toml::Value::as_table);
        let name = package
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str)
            .ok_or_else(|| WorkspaceError::Unnamed {
                path: path.to_path_buf(),
            })?
            .to_owned();
        Ok(Self {
            targets: targets(dir, &name, manifest),
            dependencies: dependencies(manifest),
            dir: dir.to_path_buf(),
            name,
        })
    }
}

fn crate_name(name: &str) -> String {
    name.replace('-', "_")
}

/// A package's targets: those its manifest lists, then those Cargo finds by convention.
/// A root file listed twice is one target, the first.
fn targets(dir: &Path, package: &str, manifest: &Table) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    let mut add = |kind, name: &str, root: PathBuf| {
        if root.is_file() && !targets.iter().any(|target| target.root == root) {
            targets.push(Target {
                kind,
                name: crate_name(name),
                root,
            });
        }
    };

    let lib = manifest.get("lib").and_then(toml::Value::as_table);
    let lib_name = lib
        .and_then(|lib| lib.get("name"))
        .and_then(toml::Value::as_str)
        .unwrap_or(package);
    let lib_path = lib
        .and_then(|lib| lib.get("path"))
        .and_then(toml::Value::as_str)
        .unwrap_or("src/lib.rs");
    add(TargetKind::Lib, lib_name, dir.join(lib_path));

    for (key, kind, dir_name) in [
        ("bin", TargetKind::Bin, "src/bin"),
        ("test", TargetKind::Test, "tests"),
        ("example", TargetKind::Example, "examples"),
        ("bench", TargetKind::Bench, "benches"),
    ] {
        for entry in manifest
            .get(key)
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(entry) = entry.as_table() else {
                continue;
            };
            let Some(name) = entry.get("name").and_then(toml::Value::as_str) else {
                continue;
            };
            let path = entry
                .get("path")
                .and_then(toml::Value::as_str)
                .map_or_else(|| format!("{dir_name}/{name}.rs"), str::to_owned);
            add(kind, name, dir.join(path));
        }
        if kind == TargetKind::Bin {
            add(kind, package, dir.join("src/main.rs"));
        }
        for (name, root) in conventional(&dir.join(dir_name)) {
            add(kind, &name, root);
        }
    }
    targets
}

/// Cargo's conventional targets in `dir`: `<name>.rs`, and `<name>/main.rs`, sorted.
fn conventional(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                Some((path.file_stem()?.to_string_lossy().into_owned(), path))
            } else if path.join("main.rs").is_file() {
                Some((
                    path.file_name()?.to_string_lossy().into_owned(),
                    path.join("main.rs"),
                ))
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found
}

/// Every dependency table's entries, including target-specific ones.
fn dependencies(manifest: &Table) -> Vec<Dependency> {
    let targets = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(Table::values)
        .filter_map(toml::Value::as_table);
    let mut found: Vec<Dependency> = std::iter::once(manifest)
        .chain(targets)
        .flat_map(|table| {
            ["dependencies", "dev-dependencies", "build-dependencies"]
                .into_iter()
                .filter_map(move |key| table.get(key).and_then(toml::Value::as_table))
        })
        .flat_map(|deps| deps.iter().map(|(key, value)| dependency(key, value)))
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup();
    found
}

fn dependency(key: &str, value: &toml::Value) -> Dependency {
    let package = value
        .as_table()
        .and_then(|table| table.get("package"))
        .and_then(toml::Value::as_str)
        .unwrap_or(key);
    Dependency {
        name: crate_name(key),
        package: package.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn finds_members_their_targets_and_their_dependencies() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/skip\"]\n",
        );
        write(
            root,
            "crates/app-core/Cargo.toml",
            "[package]\nname = \"app-core\"\n[dependencies]\nserde = \"1\"\nfmt-lib = { package = \"fmt\", version = \"1\" }\n",
        );
        write(root, "crates/app-core/src/lib.rs", "");
        write(root, "crates/app-core/src/main.rs", "");
        write(root, "crates/app-core/src/bin/tool.rs", "");
        write(root, "crates/app-core/tests/smoke.rs", "");
        write(
            root,
            "crates/skip/Cargo.toml",
            "[package]\nname = \"skip\"\n",
        );
        write(
            root,
            "crates/fixture/Cargo.toml",
            "[package]\nname = \"fixture\"\n",
        );

        let workspace = Workspace::discover(root, &|path| path.contains("fixture")).unwrap();
        assert_eq!(workspace.packages.len(), 1);
        let package = &workspace.packages[0];
        assert_eq!(package.name, "app-core");
        let targets: Vec<(TargetKind, &str)> = package
            .targets
            .iter()
            .map(|target| (target.kind, target.name.as_str()))
            .collect();
        assert_eq!(
            targets,
            [
                (TargetKind::Lib, "app_core"),
                (TargetKind::Bin, "app_core"),
                (TargetKind::Bin, "tool"),
                (TargetKind::Test, "smoke"),
            ]
        );
        assert_eq!(
            package.dependencies,
            [
                Dependency {
                    name: "fmt_lib".into(),
                    package: "fmt".into()
                },
                Dependency {
                    name: "serde".into(),
                    package: "serde".into()
                },
            ]
        );
    }

    #[test]
    fn a_directory_without_a_manifest_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            Workspace::discover(tmp.path(), &|_| false)
                .unwrap()
                .packages,
            []
        );
    }
}
