//! Swift for anvil, read with tree-sitter-swift (RFD0009, RFD0014).
//!
//! Each file is summarized from its text alone ([`summarize`]); its unit is its module
//! ([`module`]), and its names are looked up as Swift does, with [`UnitScopes`]: among
//! the members of the types they're written in (with those an extension declares), then
//! the module's top-level declarations, then those of the project's modules the file
//! imports (a name may be qualified by its module, `App.User`).

use anvil_graph::Relation;
use anvil_lang::sitter;
use anvil_lang::units::{UnitScopes, Units};
use anvil_lang::{FileSummary, Frontend, NumberedFile, Place, Summarized, ast_relations};

pub mod summarize;

/// Unused for full-AST languages.
pub const SITES: &[&str] = &[];

/// Swift, as anvil reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Swift;

/// Swift's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("swift");

/// A Swift module: a target's directory, whose files see one another's declarations.
impl Units for Swift {
    const UNIT: &'static str = "module";
}

impl Frontend for Swift {
    const NAME: &'static str = "swift";
    const PREFIX: &'static str = "swift";
    const EXTENSIONS: &'static [&'static str] = &["swift"];
    const SKIPPED: &'static [&'static str] = &["node_modules", "Pods", "Carthage", "DerivedData"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const SITES: &'static [&'static str] = SITES;
    const VERSION: u32 = 8;
    const USES_AST: bool = true;

    type Scopes = UnitScopes<Self>;

    type Parsed = anvil_lang::sitter::Parsed;

    fn summarize(text: &str) -> FileSummary {
        sitter::summarize(text, &tree_sitter_swift::LANGUAGE.into(), |tree| {
            summarize::summary(text, tree)
        })
    }

    fn summarize_with_parsed(text: &str) -> Summarized<Self::Parsed> {
        sitter::summarize_with_parsed(text, &tree_sitter_swift::LANGUAGE.into(), |tree| {
            summarize::summary(text, tree)
        })
    }

    fn summarize_again(text: &str, before: Option<Self::Parsed>) -> Summarized<Self::Parsed> {
        sitter::summarize_again(text, &tree_sitter_swift::LANGUAGE.into(), before, |tree| {
            summarize::summary(text, tree)
        })
    }

    fn is_reusable(parsed: &Self::Parsed) -> bool {
        parsed.is_reusable()
    }

    fn parse_file(text: &str) -> Option<Self::Parsed> {
        sitter::parse_file(text, &tree_sitter_swift::LANGUAGE.into())
    }

    fn numbered_facts(
        path: &str,
        summary: &FileSummary,
        parsed: &Self::Parsed,
    ) -> Option<NumberedFile> {
        Some(anvil_lang::ast::numbered::<Self>(
            path,
            summary,
            parsed.tree(),
            parsed.text(),
            &tree_sitter_swift::LANGUAGE.into(),
        ))
    }

    fn unit(path: &str, _markers: &[String], root_name: &str) -> Place {
        module(path, root_name)
    }
}

/// The Swift module of the file `path`: under `Sources/<Name>/` or `Tests/<Name>/`, the
/// module `Name`, as `SwiftPM` has it; else that of its top directory (an Xcode
/// project's target, most often), or the root's.
#[must_use]
pub fn module(path: &str, root_name: &str) -> Place {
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

#[cfg(test)]
mod tests {
    use anvil_lang::Place;

    use super::module;

    #[test]
    fn a_swift_file_is_its_package_targets_or_its_top_directorys() {
        let module = |path| module(path, "repo");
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
}
