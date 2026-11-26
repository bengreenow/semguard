//! Which files are TypeScript or JavaScript sources of the project, and which decide
//! where their imports resolve. Read through [`Inputs`], so `anvil server` sees a file
//! added, removed or changed as it sees a Rust one (RFD0002).

use std::path::Path;

use anvil_cache::Inputs;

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
    let mut file = |path: &Path, relative: String| {
        if is_source(path) {
            found.sources.push(relative);
        } else if is_config(path) {
            found.configs.push(relative);
        }
    };
    let mut wanted = anvil_cache::walk::Wanted {
        excluded,
        skipped: &|name| name == "node_modules",
        found: &mut file,
    };
    anvil_cache::walk::walk(root, inputs, &mut wanted);
    found.sources.sort_unstable();
    found.configs.sort_unstable();
    found
}

pub use anvil_cache::walk::relative;
