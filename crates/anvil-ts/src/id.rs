//! TypeScript symbols are named by where they are: a directory by its path (`src/ui`, the
//! root is `.`), a file by its path (`src/ui/button.tsx`), a declaration by its file and
//! its name (`src/ui/button.tsx#Button`), a class member after its class
//! (`src/ui/button.tsx#Button.render`). So a name says what contains it, and a file can
//! name what another file declares without reading it.

/// The project root's directory.
pub const ROOT: &str = ".";

/// The directories that contain `path`, innermost first, ending with [`ROOT`].
pub fn directories(path: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(path);
    std::iter::from_fn(move || {
        let current = rest?;
        if let Some(slash) = current.rfind('/') {
            rest = Some(&current[..slash]);
            Some(&current[..slash])
        } else {
            rest = None;
            Some(ROOT)
        }
    })
}

/// The directory that contains `path`.
pub fn parent_directory(path: &str) -> &str {
    directories(path).next().unwrap_or(ROOT)
}

/// The last part of a path.
pub fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A declaration's name in `file`.
pub fn declaration(file: &str, name: &str) -> String {
    format!("{file}#{name}")
}

/// Everything that contains the project symbol `id` and `id` itself, outermost first:
/// [`ROOT`], directories, the file, enclosing declarations.
pub fn chain(id: &str) -> Vec<&str> {
    let (file, inner) = match id.split_once('#') {
        Some((file, _)) => (file, Some(id)),
        None => (id, None),
    };
    let mut chain: Vec<&str> = directories(file).collect();
    chain.reverse();
    chain.push(file);
    if let Some(id) = inner {
        let start = file.len() + 1;
        for (at, _) in id[start..].match_indices('.') {
            chain.push(&id[..start + at]);
        }
        chain.push(id);
    }
    chain
}

/// A reference from `from` to `to`, two project symbols, lifted to their lowest common
/// ancestor: the two children of it that contain the ends. Nothing when one end contains
/// the other.
pub fn lift<'a>(from: &[&'a str], to: &[&'a str]) -> Option<(&'a str, &'a str, &'a str)> {
    let common = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    if common == 0 || common == from.len() || common == to.len() {
        return None;
    }
    Some((from[common - 1], from[common], to[common]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_s_directories_end_at_the_root() {
        let dirs: Vec<&str> = directories("src/ui/button.tsx").collect();
        assert_eq!(dirs, ["src/ui", "src", "."]);
        assert_eq!(directories("main.ts").collect::<Vec<_>>(), ["."]);
    }

    #[test]
    fn a_symbol_s_chain_is_every_container() {
        assert_eq!(
            chain("src/ui/button.tsx#Button.render"),
            [
                ".",
                "src",
                "src/ui",
                "src/ui/button.tsx",
                "src/ui/button.tsx#Button",
                "src/ui/button.tsx#Button.render"
            ]
        );
        assert_eq!(chain("main.ts"), [".", "main.ts"]);
    }

    #[test]
    fn a_reference_lifts_to_the_children_of_the_common_ancestor() {
        let from = chain("src/a/x.ts#f");
        let to = chain("src/b/y.ts#g");
        assert_eq!(lift(&from, &to), Some(("src", "src/a", "src/b")));
        let sibling = chain("src/a/z.ts#h");
        assert_eq!(
            lift(&from, &sibling),
            Some(("src/a", "src/a/x.ts", "src/a/z.ts"))
        );
        // A file's declaration referring to its file's other declaration.
        assert_eq!(
            lift(&from, &chain("src/a/x.ts#k")),
            Some(("src/a/x.ts", "src/a/x.ts#f", "src/a/x.ts#k"))
        );
        // A member referring to its own class.
        assert_eq!(lift(&chain("a.ts#C.m"), &chain("a.ts#C")), None);
    }
}
