//! Which files of a project are Swift's and C#'s, and what compiles each: a Swift
//! module, a C# project.
//!
//! A Swift file under `Sources/<Name>/` or `Tests/<Name>/` is the module `Name`'s, as
//! `SwiftPM` has it; another is the module of its top directory (an Xcode project's
//! target, most often), or the root's. A C# file is the project's whose `.csproj` is in
//! its nearest directory with one, or the root's.

use std::path::{Path, PathBuf};

use anvil_cache::Inputs;
use anvil_cache::walk::{self, Wanted};
use rustc_hash::FxHashMap;

use crate::Language;
use crate::ids::base_name;

/// What compiles a set of files: a Swift module or a C# project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub language: Language,
    /// `swift:Sources/App`, `cs:src/App`.
    pub id: String,
    /// `App`: a Swift module's name, a C# project's file's.
    pub name: String,
}

/// A file a frontend reads.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Its path from the root, with `/`.
    pub name: String,
    pub path: PathBuf,
    pub language: Language,
    /// Its unit's index in [`Layout::units`].
    pub unit: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub units: Vec<Unit>,
    /// Sorted by name.
    pub files: Vec<SourceFile>,
}

/// Which languages are read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Languages {
    pub swift: bool,
    pub csharp: bool,
}

impl Languages {
    #[must_use]
    pub const fn any(self) -> bool {
        self.swift || self.csharp
    }

    const fn reads(self, language: Language) -> bool {
        match language {
            Language::Swift => self.swift,
            Language::CSharp => self.csharp,
        }
    }
}

/// Directories that hold what's built or fetched, never a project's own code.
fn is_skipped(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | "Pods" | "Carthage" | "DerivedData" | "bin" | "obj" | "packages"
    )
}

/// The Swift and C# files under `root` that a `.gitignore` doesn't ignore, nor
/// `excluded`, of the languages read, and what compiles each.
pub fn layout(
    root: &Path,
    excluded: &(dyn Fn(&str) -> bool + Sync),
    inputs: &Inputs,
    languages: Languages,
) -> Layout {
    let mut found: Vec<(String, PathBuf, Language)> = Vec::new();
    let mut projects: Vec<String> = Vec::new();
    let mut file = |path: &Path, name: String| {
        let extension = path.extension().and_then(|e| e.to_str());
        match extension {
            Some("csproj") => projects.push(name),
            Some(extension) => {
                if let Some(language) = Language::of_extension(extension)
                    && languages.reads(language)
                {
                    found.push((name, path.to_path_buf(), language));
                }
            }
            None => {}
        }
    };
    let mut wanted = Wanted {
        excluded,
        skipped: &is_skipped,
        found: &mut file,
    };
    walk::walk(root, inputs, &mut wanted);
    found.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    projects.sort_unstable();

    let root_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("root")
        .to_owned();
    let mut units = Units::default();
    let files = found
        .into_iter()
        .map(|(name, path, language)| {
            let unit = match language {
                Language::Swift => swift_module(&name, &root_name),
                Language::CSharp => csharp_project(&name, &projects, &root_name),
            };
            let unit = units.of(language, unit);
            SourceFile {
                name,
                path,
                language,
                unit,
            }
        })
        .collect();
    Layout {
        units: units.all,
        files,
    }
}

/// Where a unit is, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// Its directory, from the root.
    dir: String,
    name: String,
}

impl Place {
    fn new(dir: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            dir: dir.into(),
            name: name.into(),
        }
    }
}

#[derive(Default)]
struct Units {
    all: Vec<Unit>,
    by_id: FxHashMap<String, usize>,
}

impl Units {
    /// The index of the unit of `language` at `place`, added if it's new.
    fn of(&mut self, language: Language, place: Place) -> usize {
        let id = format!("{}:{}", language.prefix(), place.dir);
        if let Some(&ix) = self.by_id.get(&id) {
            return ix;
        }
        self.all.push(Unit {
            language,
            id: id.clone(),
            name: place.name,
        });
        self.by_id.insert(id, self.all.len() - 1);
        self.all.len() - 1
    }
}

/// The Swift module of the file `path`.
fn swift_module(path: &str, root_name: &str) -> Place {
    let parts: Vec<&str> = path.split('/').collect();
    let package = parts
        .iter()
        .take(parts.len().saturating_sub(2))
        .position(|part| matches!(*part, "Sources" | "Tests"));
    if let Some(at) = package {
        return Place::new(parts[..=at + 1].join("/"), parts[at + 1]);
    }
    match parts.as_slice() {
        [top, _, ..] => Place::new(*top, *top),
        _ => Place::new(".", root_name),
    }
}

/// The C# project of the file `path`: its nearest directory's `.csproj` (`projects`,
/// sorted paths from the root).
fn csharp_project(path: &str, projects: &[String], root_name: &str) -> Place {
    let mut dir = path;
    while let Some(slash) = dir.rfind('/') {
        dir = &dir[..slash];
        if let Some(project) = project_in(projects, dir) {
            return Place::new(dir, project);
        }
    }
    Place::new(
        ".",
        project_in(projects, "").unwrap_or_else(|| root_name.to_owned()),
    )
}

/// The name of the first `.csproj` right in `dir` (`""` for the root).
fn project_in(projects: &[String], dir: &str) -> Option<String> {
    projects.iter().find_map(|project| {
        let parent = project.rfind('/').map_or("", |slash| &project[..slash]);
        (parent == dir).then(|| base_name(project).trim_end_matches(".csproj").to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::{Place, csharp_project, swift_module};

    #[test]
    fn a_swift_file_is_its_package_targets_or_its_top_directorys() {
        let module = |path| swift_module(path, "repo");
        assert_eq!(
            module("Sources/App/Models/User.swift"),
            Place::new("Sources/App", "App")
        );
        assert_eq!(
            module("pkgs/kit/Tests/KitTests/A.swift"),
            Place::new("pkgs/kit/Tests/KitTests", "KitTests")
        );
        assert_eq!(
            module("MyApp/Views/Home.swift"),
            Place::new("MyApp", "MyApp")
        );
        assert_eq!(module("Package.swift"), Place::new(".", "repo"));
    }

    #[test]
    fn a_csharp_file_is_its_nearest_projects() {
        let projects = vec![
            "src/App/App.csproj".to_owned(),
            "src/App/Tests/App.Tests.csproj".to_owned(),
        ];
        let project = |path| csharp_project(path, &projects, "repo");
        assert_eq!(
            project("src/App/Services/UserService.cs"),
            Place::new("src/App", "App")
        );
        assert_eq!(
            project("src/App/Tests/UserTests.cs"),
            Place::new("src/App/Tests", "App.Tests")
        );
        assert_eq!(project("tools/Gen.cs"), Place::new(".", "repo"));
    }
}
