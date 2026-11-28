//! Every relation rules can read, documented: its signature, what a fact of it says,
//! whether it's a file's syntax or the project's, and the kinds a `*:syntax` relation
//! has. `anvil mcp` answers agents from it.

use anvil_graph::Relation;

use crate::rules::{Language, produced};

/// A relation, with what a rule needs to know to read it.
#[derive(Debug, Clone)]
pub struct Documented {
    pub relation: &'static Relation,
    /// The language whose files it's the syntax of: a rule that reads it is checked one
    /// file at a time, and can't read the project's relations. `None` for the project's.
    pub syntax_of: Option<Language>,
    /// The kinds its `Kind` argument takes, for a `*:syntax` relation.
    pub kinds: Vec<&'static str>,
}

/// Every relation, documented, in [`produced`]'s order.
#[must_use]
pub fn relations() -> Vec<Documented> {
    produced()
        .map(|relation| Documented {
            relation,
            syntax_of: Language::of_syntax(relation.name),
            kinds: kinds(relation.name),
        })
        .collect()
}

/// The kinds of the `*:syntax` relation `relation`; empty for any other.
fn kinds(relation: &str) -> Vec<&'static str> {
    match relation {
        "rust:syntax" => anvil_lang_rust::syntax_kinds(),
        "swift:syntax" => anvil_lang_swift::SITES.to_vec(),
        "cs:syntax" => anvil_lang_csharp::SITES.to_vec(),
        "py:syntax" => anvil_lang_python::SITES.to_vec(),
        "ts:syntax" => anvil_lang_ts::SYNTAX_KINDS.to_vec(),
        _ => crate::grammars::Grammar::ALL
            .iter()
            .find(|grammar| relation.strip_suffix(":syntax") == Some(grammar.prefix()))
            .map_or_else(Vec::new, |grammar| grammar.sites().to_vec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_relation_has_a_doc_and_named_arguments_once_each() {
        let mut names = std::collections::BTreeSet::new();
        for relation in produced() {
            assert!(names.insert(relation.name), "`{}` twice", relation.name);
            assert!(!relation.doc.is_empty(), "`{}` has no doc", relation.name);
            let mut args = std::collections::BTreeSet::new();
            for arg in relation.args {
                assert!(
                    arg.starts_with(|c: char| c.is_ascii_uppercase()),
                    "`{}`'s argument `{arg}` isn't a variable",
                    relation.name
                );
                assert!(args.insert(arg), "`{}` names `{arg}` twice", relation.name);
            }
        }
    }

    #[test]
    fn every_syntax_relation_says_its_kinds() {
        for relation in produced().filter(|r| r.name.ends_with(":syntax")) {
            assert!(
                !kinds(relation.name).is_empty(),
                "`{}` has no kinds",
                relation.name
            );
        }
    }
}
