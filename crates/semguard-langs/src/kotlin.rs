//! Kotlin for semguard, read with tree-sitter-kotlin-ng (RFD0016).
//!
//! Each file is summarized from its text alone, with the queries in `queries/`. Its unit
//! is its package under `src/<set>/kotlin` (or `src/<set>/java`), or its directory
//! outside Gradle/Maven layout. An import names the package of the declaration it imports
//! (`import com.acme.shop.Order` and `import com.acme.shop.*` both name `com.acme.shop`).

use semguard_graph::Relation;
use semguard_lang::grammar::{C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// Kotlin, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Kotlin;

/// Kotlin's frontend.
pub type Frontend = Sitter<Kotlin>;

/// Kotlin's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("kotlin");

/// A Kotlin package: its files see one another's declarations without an import.
impl Units for Kotlin {
    const UNIT: &'static str = "package";
}

impl Grammar for Kotlin {
    const NAME: &'static str = "kotlin";
    const PREFIX: &'static str = "kotlin";
    const EXTENSIONS: &'static [&'static str] = &["kt", "kts"];
    const SKIPPED: &'static [&'static str] = &["build", ".gradle", "target", "out", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/kotlin/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/kotlin/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["line_comment", "block_comment"];
    const COMMENTS: Comments = C_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_kotlin_ng::LANGUAGE.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        package(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        imported_package(written)
    }
}

/// The package of the file at `path`: its directory under a `src/<set>/kotlin` or
/// `src/<set>/java` source root, or its directory.
fn package(path: &str, root_name: &str) -> Place {
    let dirs: Vec<&str> = path.split('/').collect();
    let dirs = &dirs[..dirs.len().saturating_sub(1)];
    let source_root = dirs
        .windows(3)
        .position(|w| w[0] == "src" && (w[2] == "kotlin" || w[2] == "java"))
        .map(|at| at + 3);
    let Some(at) = source_root else {
        return directory_unit(path, root_name);
    };
    match &dirs[at..] {
        [] => Place::new(".", root_name),
        pkg => Place::new(pkg.join("/"), *pkg.last().unwrap_or(&root_name)),
    }
}

/// The package a Kotlin import declaration names: `import com.acme.shop.Order`,
/// `import com.acme.shop.Order as ShopOrder`, and `import com.acme.shop.*` all name
/// `["com", "acme", "shop"]`.
fn imported_package(written: &str) -> Vec<String> {
    let decl = written
        .trim()
        .trim_start_matches("import")
        .trim_end_matches(';')
        .trim();
    let without_alias = decl.split(" as ").next().unwrap_or(decl).trim();
    let mut path: Vec<String> = without_alias
        .split('.')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if path.len() > 1 {
        path.pop();
    }
    path
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;

    use super::{imported_package, package};

    #[test]
    fn a_kotlin_file_is_its_package_under_its_source_root() {
        let unit = |path| package(path, "repo");
        assert_eq!(
            unit("src/main/kotlin/com/acme/shop/Order.kt"),
            Place::new("com/acme/shop", "shop")
        );
        assert_eq!(
            unit("src/test/kotlin/com/acme/shop/OrderTest.kt"),
            Place::new("com/acme/shop", "shop")
        );
        assert_eq!(unit("shop/Order.kt"), Place::new("shop", "shop"));
    }

    #[test]
    fn an_import_names_its_package() {
        assert_eq!(
            imported_package("import com.acme.shop.Order"),
            ["com", "acme", "shop"]
        );
        assert_eq!(
            imported_package("import com.acme.shop.*"),
            ["com", "acme", "shop"]
        );
        assert_eq!(
            imported_package("import com.acme.shop.Order as ShopOrder"),
            ["com", "acme", "shop"]
        );
    }
}
