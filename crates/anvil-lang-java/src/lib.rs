//! Java for anvil, read with tree-sitter-java (RFD0016).
//!
//! Each file is summarized from its text alone, with the queries in `queries/`. Its unit
//! is its package. In Maven's and Gradle's layout a package's directory is under a
//! source root, `src/<set>/java/`, and the same package in `src/main/java` and
//! `src/test/java` is one package: a test sees its package's classes without importing
//! them, as `javac` does with both on its classpath. Outside that layout a package is its
//! directory. An import names the package of the class it imports (`com.acme.shop` for
//! `import com.acme.shop.Order;`, `import com.acme.shop.*;` and `import static
//! com.acme.shop.Prices.total;`), whose classes the file then sees.

use anvil_graph::Relation;
use anvil_lang::grammar::{C_COMMENTS, Comments, Grammar, Queries, Sitter, directory_unit};
use anvil_lang::units::Units;
use anvil_lang::{Place, grammar_queries, syntax_relations};

/// Java, as anvil reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Java;

/// Java's frontend.
pub type Frontend = Sitter<Java>;

/// Java's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = syntax_relations!("java");

/// The kinds of `java:syntax`: what `queries/sites.scm` captures.
pub const SITES: &[&str] = &[
    "main_method",
    "print",
    "print_stack_trace",
    "empty_catch",
    "catch_generic",
    "throws_generic",
    "override",
    "exit",
    "sleep",
    "placeholder",
    "suppress_all",
];

/// A Java package: its classes see one another's without an import.
impl Units for Java {
    const UNIT: &'static str = "package";
}

impl Grammar for Java {
    const NAME: &'static str = "java";
    const PREFIX: &'static str = "java";
    const EXTENSIONS: &'static [&'static str] = &["java"];
    const SKIPPED: &'static [&'static str] = &["target", "build", "out", ".gradle", "node_modules"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const SITES: &'static [&'static str] = SITES;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/imports.scm");
    const SITES_QUERY: &'static str = include_str!("../queries/sites.scm");
    const SEPARATORS: &'static [&'static str] = &["."];
    const COMMENT_NODES: &'static [&'static str] = &["line_comment", "block_comment"];
    const COMMENTS: Comments = C_COMMENTS;
    const NESTS: &'static [&'static str] = &[
        "if_statement",
        "for_statement",
        "enhanced_for_statement",
        "while_statement",
        "do_statement",
        "switch_expression",
        "try_statement",
        "try_with_resources_statement",
    ];

    fn language() -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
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

/// The package of the file at `path`: its directory under a `src/<set>/java` source
/// root, or its directory.
#[must_use]
pub fn package(path: &str, root_name: &str) -> Place {
    let dirs: Vec<&str> = path.split('/').collect();
    let dirs = &dirs[..dirs.len().saturating_sub(1)];
    let source_root = dirs
        .windows(3)
        .position(|w| w[0] == "src" && w[2] == "java")
        .map(|at| at + 3);
    let Some(at) = source_root else {
        return directory_unit(path, root_name);
    };
    match &dirs[at..] {
        [] => Place::new(".", root_name),
        package => Place::new(package.join("/"), *package.last().unwrap_or(&root_name)),
    }
}

/// The package an import declaration names: `import com.acme.Order;` and `import
/// com.acme.*;` name `com.acme`, and so do `import static com.acme.Prices.total;` and
/// `import static com.acme.Prices.*;`, whose class is `Prices`.
#[must_use]
pub fn imported_package(written: &str) -> Vec<String> {
    let declaration = written
        .trim()
        .trim_start_matches("import")
        .trim_end_matches(';')
        .trim();
    let (is_static, name) = match declaration.strip_prefix("static") {
        Some(rest) if rest.starts_with(char::is_whitespace) => (true, rest.trim()),
        _ => (false, declaration),
    };
    let mut path: Vec<String> = name
        .split('.')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    // The class, or the class's members (`*`, `total`), and for a static import its class.
    let imported = if is_static { 2 } else { 1 };
    path.truncate(path.len().saturating_sub(imported));
    path
}

#[cfg(test)]
mod tests {
    use anvil_lang::Place;

    use super::{imported_package, package};

    #[test]
    fn a_java_file_is_its_package_under_its_source_root() {
        let unit = |path| package(path, "repo");
        assert_eq!(
            unit("src/main/java/com/acme/shop/Order.java"),
            Place::new("com/acme/shop", "shop")
        );
        assert_eq!(
            unit("shop/src/test/java/com/acme/shop/OrderTest.java"),
            Place::new("com/acme/shop", "shop"),
            "a test is in its package, in another module's source root too"
        );
        assert_eq!(
            unit("src/main/java/Main.java"),
            Place::new(".", "repo"),
            "the unnamed package"
        );
        assert_eq!(unit("tools/Gen.java"), Place::new("tools", "tools"));
    }

    #[test]
    fn an_import_names_its_classs_package() {
        let names = |written| imported_package(written).join(".");
        assert_eq!(names("import com.acme.shop.Order;"), "com.acme.shop");
        assert_eq!(names("import com.acme.shop.*;"), "com.acme.shop");
        assert_eq!(
            names("import static com.acme.shop.Prices.total;"),
            "com.acme.shop"
        );
        assert_eq!(
            names("import static com.acme.shop.Prices.*;"),
            "com.acme.shop"
        );
        assert_eq!(names("import  java.util . List ;"), "java.util");
    }
}
