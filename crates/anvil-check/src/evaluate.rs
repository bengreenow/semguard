//! Running rules against a project's facts: every answer is a violation.

use std::sync::Arc;

use anvil_graph::{FactSet, FactValue};
use datafox::{DatafoxClient, DatafoxConfig, Value};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::config::Severity;
use crate::rules::Rule;
use crate::store::FactIndex;

#[derive(Debug, thiserror::Error)]
#[error("rule `{rule}`: {source}")]
pub struct EvalError {
    pub rule: String,
    pub source: datafox::Error,
}

/// A value a violation binds.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Binding {
    Str(String),
    Int(i64),
}

impl std::fmt::Display for Binding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Str(text) => f.write_str(text),
            Self::Int(number) => write!(f, "{number}"),
        }
    }
}

/// Where a violation is: a file relative to the project root, and a line.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Site {
    pub file: String,
    pub line: u32,
}

/// One answer to a rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    pub rule: String,
    pub severity: Severity,
    pub summary: String,
    /// The `File` and `Line` the answer binds, else where the first symbol it binds is
    /// defined.
    pub site: Option<Site>,
    /// The answer's variables, in the order the rule names them.
    pub bindings: Vec<(String, Binding)>,
}

/// The facts some queries read, as a datafox store, and where each symbol is defined.
pub struct Store {
    storage: FactIndex,
    definitions: FxHashMap<Arc<str>, Site>,
}

impl Store {
    /// The store for queries that read `relations`; [`Store::answers`] finds nothing in any
    /// other relation.
    #[must_use]
    pub fn new<'a>(facts: &FactSet, relations: impl IntoIterator<Item = &'a str>) -> Self {
        let storage = FactIndex::new(facts, relations);
        let mut definitions = FxHashMap::default();
        for row in facts.get("defined_at") {
            if let [
                FactValue::Str(symbol),
                FactValue::Str(file),
                FactValue::Int(line),
            ] = row.as_slice()
            {
                let line = u32::try_from(*line).unwrap_or(0);
                definitions.insert(
                    Arc::clone(symbol),
                    Site {
                        file: file.to_string(),
                        line,
                    },
                );
            }
        }
        Self {
            storage,
            definitions,
        }
    }

    /// Every answer to `query`, as variable bindings.
    ///
    /// # Errors
    /// If datafox can't evaluate the query.
    pub fn answers(
        &self,
        query: &datafox::Query,
        variables: &[String],
    ) -> Result<Vec<Vec<(String, Binding)>>, datafox::Error> {
        let client = DatafoxClient::new(DatafoxConfig::new(&self.storage))?;
        Ok(client
            .eval(query)?
            .map(|answer| {
                variables
                    .iter()
                    .filter_map(|variable| {
                        Some((variable.clone(), binding(answer.lookup(variable)?)))
                    })
                    .collect()
            })
            .collect())
    }

    fn site(&self, bindings: &[(String, Binding)]) -> Option<Site> {
        let named = |name: &str| {
            bindings
                .iter()
                .find(|(variable, _)| variable == name)
                .map(|(_, value)| value)
        };
        if let (Some(Binding::Str(file)), Some(Binding::Int(line))) = (named("File"), named("Line"))
        {
            return Some(Site {
                file: file.clone(),
                line: u32::try_from(*line).unwrap_or(0),
            });
        }
        bindings.iter().find_map(|(_, value)| match value {
            Binding::Str(symbol) => self.definitions.get(symbol.as_str()).cloned(),
            Binding::Int(_) => None,
        })
    }
}

fn binding(value: &Value) -> Binding {
    match value {
        Value::String(text) => Binding::Str(text.clone()),
        Value::Integer(number) => Binding::Int(*number),
    }
}

/// Runs every rule that isn't off, and returns its violations: errors first, then by rule,
/// file and line. An answer a rule gives twice (from two of its queries) is one violation.
///
/// # Errors
/// If a rule can't be evaluated.
pub fn evaluate(rules: &[Rule], store: &Store) -> Result<Vec<Violation>, EvalError> {
    let mut violations = Vec::new();
    for rule in rules.iter().filter(|rule| rule.severity != Severity::Off) {
        let mut seen = FxHashSet::default();
        for query in &rule.queries {
            let answers = store
                .answers(query, &rule.variables)
                .map_err(|source| EvalError {
                    rule: rule.name.clone(),
                    source,
                })?;
            for bindings in answers {
                if !seen.insert(bindings.clone()) {
                    continue;
                }
                violations.push(Violation {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    summary: rule.summary.clone(),
                    site: store.site(&bindings),
                    bindings,
                });
            }
        }
    }
    violations.sort_by(|a, b| {
        (a.severity, &a.rule, &a.site, &a.bindings).cmp(&(
            b.severity,
            &b.rule,
            &b.site,
            &b.bindings,
        ))
    });
    Ok(violations)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::rules::{Relations, parse};

    fn facts() -> FactSet {
        let mut facts = FactSet::new();
        let s = |text: &str| FactValue::from(text);
        facts.insert(
            "ref",
            vec![
                s("app::server::start"),
                s("std::env::var"),
                s("call"),
                s("src/server.rs"),
                31u32.into(),
            ],
        );
        facts.insert(
            "ref",
            vec![
                s("app::config::load"),
                s("std::env::var"),
                s("call"),
                s("src/config.rs"),
                4u32.into(),
            ],
        );
        facts.insert("within", vec![s("app::config::load"), s("app::config")]);
        facts.insert("within", vec![s("app::server::start"), s("app::server")]);
        facts.insert(
            "defined_at",
            vec![s("app::server::start"), s("src/server.rs"), 30u32.into()],
        );
        facts
    }

    fn store(rule: &Rule) -> Store {
        Store::new(&facts(), rule.relations.iter().map(String::as_str))
    }

    fn rule(source: &str, severity: Severity) -> Rule {
        parse(
            "env-chokepoint",
            Path::new("r.dl"),
            source,
            severity,
            &Relations::known(),
        )
        .unwrap()
    }

    #[test]
    fn every_answer_is_a_violation_at_the_file_and_line_it_binds() {
        let rule = rule(
            "% Only `config` reads the environment.\nref(From, To, _, File, Line), startsWith(To, \"std::env::\"), !within(From, \"app::config\")",
            Severity::Deny,
        );
        let store = store(&rule);
        let violations = evaluate(&[rule], &store).unwrap();
        assert_eq!(violations.len(), 1);
        let violation = &violations[0];
        assert_eq!(violation.summary, "Only `config` reads the environment.");
        assert_eq!(
            violation.site,
            Some(Site {
                file: "src/server.rs".into(),
                line: 31
            })
        );
        assert_eq!(
            violation.bindings[0],
            ("From".into(), Binding::Str("app::server::start".into()))
        );
    }

    #[test]
    fn without_file_and_line_the_first_symbol_says_where() {
        let rule = rule(
            "ref(From, \"std::env::var\", _, _, _), !within(From, \"app::config\")",
            Severity::Warn,
        );
        let store = store(&rule);
        let violations = evaluate(&[rule], &store).unwrap();
        assert_eq!(
            violations[0].site,
            Some(Site {
                file: "src/server.rs".into(),
                line: 30
            })
        );
    }

    #[test]
    fn rules_that_are_off_are_not_run() {
        let rule = rule("ref(From, _, _, _, _)", Severity::Off);
        let store = store(&rule);
        assert_eq!(evaluate(&[rule], &store).unwrap(), []);
    }
}
