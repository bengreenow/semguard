//! What an import names: a file of the project, a package, or nothing anvil could find,
//! as TypeScript would resolve it (with the nearest `tsconfig.json`'s `paths`).

use std::path::{Component, Path, PathBuf};

use oxc_resolver::{ResolveOptions, Resolver, TsconfigDiscovery};

/// Where an import specifier leads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    /// A file of the project, by its path from the root.
    Project(String),
    /// A package (or a Node built-in), as written: `react`, `node:fs`, `lodash/fp`.
    External(String),
    /// Nothing anvil could resolve, as written.
    Unresolved(String),
}

impl Target {
    /// The target's name: its path, or the specifier.
    pub fn id(&self) -> &str {
        match self {
            Self::Project(path) => path,
            Self::External(specifier) | Self::Unresolved(specifier) => specifier,
        }
    }
}

/// Resolves imports in one project, caching what it reads of the file system.
pub struct Imports {
    root: PathBuf,
    resolver: Resolver,
    /// The same, without `tsconfig.json`: for a relative import where the nearest one
    /// can't be read, as when it extends a package that isn't installed (n8n's do, in a
    /// checkout before `pnpm install`). A relative path doesn't need its `paths`.
    plain: Resolver,
}

impl Imports {
    pub fn new(root: &Path) -> Self {
        let extensions = [
            ".ts", ".tsx", ".d.ts", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json",
        ];
        let options = ResolveOptions {
            tsconfig: Some(TsconfigDiscovery::Auto),
            extensions: extensions.iter().map(|e| (*e).to_owned()).collect(),
            // TypeScript lets `./x.js` name `./x.ts`.
            extension_alias: vec![
                (
                    ".js".to_owned(),
                    vec![".ts".into(), ".tsx".into(), ".js".into(), ".jsx".into()],
                ),
                (".jsx".to_owned(), vec![".tsx".into(), ".jsx".into()]),
                (".mjs".to_owned(), vec![".mts".into(), ".mjs".into()]),
                (".cjs".to_owned(), vec![".cts".into(), ".cjs".into()]),
            ],
            condition_names: ["types", "import", "require", "node", "default"]
                .iter()
                .map(|c| (*c).to_owned())
                .collect(),
            main_fields: ["types", "module", "main"]
                .iter()
                .map(|f| (*f).to_owned())
                .collect(),
            ..ResolveOptions::default()
        };
        let resolver = Resolver::new(options);
        let plain = resolver.clone_with_options(ResolveOptions {
            tsconfig: None,
            ..resolver.options().clone()
        });
        Self {
            root: root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
            resolver,
            plain,
        }
    }

    /// Forgets what was read of the file system: after files were added or removed, or a
    /// `tsconfig.json` or `package.json` changed.
    pub fn forget(&self) {
        self.resolver.clear_cache();
        self.plain.clear_cache();
    }

    /// Where `specifier`, imported by the project file `file`, leads.
    pub fn resolve(&self, file: &str, specifier: &str) -> Target {
        let importer = self.root.join(file);
        let resolve = |resolver: &Resolver| {
            resolver.resolve_file(&importer, specifier).or_else(|err| {
                // TypeScript lets `./x.js` name `./x.d.ts`, which the extension aliases don't
                // reach: the specifier without its extension does.
                match script_stem(specifier) {
                    Some(stem) if is_relative(specifier) => resolver.resolve_file(&importer, stem),
                    _ => Err(err),
                }
            })
        };
        let resolved = resolve(&self.resolver).or_else(|err| {
            if is_relative(specifier) {
                resolve(&self.plain)
            } else {
                Err(err)
            }
        });
        match resolved {
            Ok(resolution) => match self.project_path(resolution.path()) {
                Some(path) => Target::Project(path),
                None => Target::External(specifier.to_owned()),
            },
            Err(_) if is_relative(specifier) => Target::Unresolved(specifier.to_owned()),
            // A package anvil can't find (not installed, or only types) is still a package.
            Err(_) => Target::External(specifier.to_owned()),
        }
    }

    /// `path` from the project root, if it's the project's (and not an installed package's).
    fn project_path(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.root).ok()?;
        let mut parts = Vec::new();
        for component in relative.components() {
            match component {
                Component::Normal(part) => {
                    let part = part.to_str()?;
                    if part == "node_modules" {
                        return None;
                    }
                    parts.push(part);
                }
                _ => return None,
            }
        }
        Some(parts.join("/"))
    }
}

/// `specifier` without a JavaScript extension, if it has one.
fn script_stem(specifier: &str) -> Option<&str> {
    [".js", ".jsx", ".mjs", ".cjs"]
        .iter()
        .find_map(|extension| specifier.strip_suffix(extension))
}

fn is_relative(specifier: &str) -> bool {
    specifier.starts_with("./")
        || specifier.starts_with("../")
        || specifier == "."
        || specifier == ".."
}
