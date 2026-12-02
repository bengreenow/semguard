//! C# for anvil, read with tree-sitter-c-sharp (RFD0009, RFD0014).
//!
//! Each file is summarized from its text alone ([`summarize`]); its unit is the project
//! whose `.csproj` is in its nearest directory with one ([`project`]), and its names are
//! looked up as C# does ([`scopes`]): among the members of the types they're written in
//! (with those another `partial` part declares), then in its namespace and those
//! enclosing it, then those its file's `using`s name.

use anvil_graph::Relation;
use anvil_lang::sitter;
use anvil_lang::{FileSummary, Frontend, NumberedFile, Place, Summarized, ast_relations};

pub mod scopes;
pub mod summarize;

/// Unused for full-AST languages.
pub const SITES: &[&str] = &[];

/// C#, as anvil reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct CSharp;

/// C#'s syntax relations; `cs:namespace` names the namespace of each type outside any.
pub const SYNTAX: &[Relation] = ast_relations!(
    "cs",
    Relation::new(
        "cs:namespace",
        &["S", "Ns"],
        "The namespace of type `S`, written outside any other type.",
    ),
);

impl Frontend for CSharp {
    const NAME: &'static str = "csharp";
    const PREFIX: &'static str = "cs";
    const EXTENSIONS: &'static [&'static str] = &["cs"];
    const SKIPPED: &'static [&'static str] = &["node_modules", "bin", "obj", "packages"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const SITES: &'static [&'static str] = SITES;
    const VERSION: u32 = 8;
    const USES_AST: bool = true;

    type Scopes = scopes::CSharpScopes;

    type Parsed = anvil_lang::sitter::Parsed;

    fn summarize(text: &str) -> FileSummary {
        sitter::summarize(text, &tree_sitter_c_sharp::LANGUAGE.into(), |tree| {
            summarize::summary(text, tree)
        })
    }

    fn summarize_with_parsed(text: &str) -> Summarized<Self::Parsed> {
        sitter::summarize_with_parsed(text, &tree_sitter_c_sharp::LANGUAGE.into(), |tree| {
            summarize::summary(text, tree)
        })
    }

    fn summarize_again(text: &str, before: Option<Self::Parsed>) -> Summarized<Self::Parsed> {
        sitter::summarize_again(
            text,
            &tree_sitter_c_sharp::LANGUAGE.into(),
            before,
            |tree| summarize::summary(text, tree),
        )
    }

    fn is_reusable(parsed: &Self::Parsed) -> bool {
        parsed.is_reusable()
    }

    fn parse_file(text: &str) -> Option<Self::Parsed> {
        sitter::parse_file(text, &tree_sitter_c_sharp::LANGUAGE.into())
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
            &tree_sitter_c_sharp::LANGUAGE.into(),
        ))
    }

    fn is_marker(name: &str) -> bool {
        name.ends_with(".csproj")
    }

    fn unit(path: &str, markers: &[String], root_name: &str) -> Place {
        project(path, markers, root_name)
    }
}

/// The C# project of the file `path`: its nearest directory's `.csproj` (`projects`,
/// sorted paths from the root), or the root's.
#[must_use]
pub fn project(path: &str, projects: &[String], root_name: &str) -> Place {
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
        let (parent, base) = project.rsplit_once('/').unwrap_or(("", project));
        (parent == dir).then(|| base.trim_end_matches(".csproj").to_owned())
    })
}

#[cfg(test)]
mod tests {
    use anvil_lang::Place;

    use super::project;

    #[test]
    fn a_csharp_file_is_its_nearest_projects() {
        let projects = vec![
            "src/App/App.csproj".to_owned(),
            "src/App/Tests/App.Tests.csproj".to_owned(),
        ];
        let project = |path| project(path, &projects, "repo");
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
