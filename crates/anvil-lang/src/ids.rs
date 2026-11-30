//! Swift and C# symbols are named by where they are, as TypeScript's are: a file by its
//! path (`Sources/App/User.swift`), a declaration by its file and the names of what
//! contains it (`Sources/App/User.swift#User.greet`), the second of a name in the same
//! place with ` #2` (an overload). So one file's facts name its symbols as the
//! project's do. A Swift module is `swift:` and its directory (`swift:Sources/App`), a
//! C# project `cs:` and its (`cs:src/App`).

use rustc_hash::FxHashMap;

use crate::summary::Decl;

/// Each of `decls`' id, in the file at `path`.
#[must_use]
pub fn decls(path: &str, decls: &[Decl]) -> Vec<String> {
    let mut taken: FxHashMap<String, u32> = FxHashMap::default();
    let mut ids: Vec<String> = Vec::with_capacity(decls.len());
    for decl in decls {
        // Joined by hand: a project places every declaration on every check.
        let (outer, separator) = match decl.parent {
            Some(parent) => (ids[parent as usize].as_str(), '.'),
            None => (path, '#'),
        };
        let mut id = String::with_capacity(outer.len() + 1 + decl.name.len());
        id.push_str(outer);
        id.push(separator);
        id.push_str(&decl.name);
        let seen = if let Some(seen) = taken.get_mut(id.as_str()) {
            *seen += 1;
            *seen
        } else {
            taken.insert(id.clone(), 1);
            1
        };
        if seen > 1 {
            id.push_str(" #");
            id.push_str(&seen.to_string());
        }
        ids.push(id);
    }
    ids
}

/// The last part of a path.
#[must_use]
pub fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
