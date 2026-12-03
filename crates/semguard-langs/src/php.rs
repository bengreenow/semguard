//! PHP for semguard, read with tree-sitter-php (RFD0016).
//!
//! Each file is summarized from its text alone, with the queries in `queries/`. Its unit
//! is its directory, matching PSR-4 namespace directories. A `use` declaration imports
//! another namespace's class or namespace (`use App\Shop\Order;` names `App/Shop`, and
//! `use App\Shop\Order as ShopOrder;` aliases it).

use semguard_graph::Relation;
use semguard_lang::grammar::{Comments, Grammar, Queries, Sitter, directory_unit};
use semguard_lang::units::Units;
use semguard_lang::{Place, ast_relations, grammar_queries};

/// PHP, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Php;

/// PHP's frontend.
pub type Frontend = Sitter<Php>;

/// PHP's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("php");

/// PHP comments: `//`, `#`, and `/* */`, with `/**` for `PHPDoc`.
pub const PHP_COMMENTS: Comments = Comments {
    line: &["//", "#"],
    block: &[("/*", "*/")],
    doc: &["/**"],
};

/// A PHP directory/namespace unit: its files see one another's declarations.
impl Units for Php {
    const UNIT: &'static str = "namespace";
}

impl Grammar for Php {
    const NAME: &'static str = "php";
    const PREFIX: &'static str = "php";
    const EXTENSIONS: &'static [&'static str] = &["php", "phtml"];
    const SKIPPED: &'static [&'static str] = &["vendor", "node_modules", ".phpunit.cache"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    const TAGS: &'static str = include_str!("../queries/php/tags.scm");
    const IMPORTS: &'static str = include_str!("../queries/php/imports.scm");
    const SEPARATORS: &'static [&'static str] = &["\\", "/"];
    const COMMENT_NODES: &'static [&'static str] = &["comment"];
    const COMMENTS: Comments = PHP_COMMENTS;

    fn language() -> tree_sitter::Language {
        tree_sitter_php::LANGUAGE_PHP.into()
    }

    fn queries() -> &'static Queries {
        grammar_queries!()
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        directory_unit(path, root_name)
    }

    fn import_path(written: &str) -> Vec<String> {
        imported_namespace(written)
    }
}

/// The namespace or directory a PHP `use` or `require`/`include` names:
/// `App\Shop\Order` names `["App", "Shop"]`; `'./shop/Order.php'` names `["shop"]`.
fn imported_namespace(written: &str) -> Vec<String> {
    let trimmed = written
        .trim()
        .trim_matches(|c| matches!(c, '\'' | '"' | ';' | '(' | ')'))
        .trim();
    if trimmed.contains('\\') {
        let mut parts: Vec<String> = trimmed
            .trim_start_matches('\\')
            .split('\\')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        if parts.len() > 1 {
            parts.pop();
        }
        return parts;
    }
    let mut parts: Vec<String> = trimmed
        .split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .map(str::to_owned)
        .collect();
    if parts.last().is_some_and(|last| {
        std::path::Path::new(last)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("php") || ext.eq_ignore_ascii_case("phtml"))
    }) {
        parts.pop();
    }
    parts
}

#[cfg(test)]
mod tests {
    use semguard_lang::Place;
    use semguard_lang::grammar::Grammar;

    use super::{Php, imported_namespace};

    #[test]
    fn a_php_file_is_its_directorys_namespace() {
        let unit = |path| Php::unit(path, &[], "app");
        assert_eq!(unit("src/Shop/Order.php"), Place::new("src/Shop", "Shop"));
        assert_eq!(unit("index.php"), Place::new(".", "app"));
    }

    #[test]
    fn a_use_or_include_names_its_namespace() {
        assert_eq!(imported_namespace(r"App\Shop\Order"), ["App", "Shop"]);
        assert_eq!(imported_namespace(r"\App\Shop\Order"), ["App", "Shop"]);
        assert_eq!(imported_namespace("'./shop/Order.php'"), ["shop"]);
    }
}
