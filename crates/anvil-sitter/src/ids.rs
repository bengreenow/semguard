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
        let base = match decl.parent {
            Some(parent) => format!("{}.{}", ids[parent as usize], decl.name),
            None => format!("{path}#{}", decl.name),
        };
        let seen = taken.entry(base.clone()).or_insert(0);
        *seen += 1;
        ids.push(if *seen == 1 {
            base
        } else {
            format!("{base} #{seen}")
        });
    }
    ids
}

/// The last part of a path.
#[must_use]
pub fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
