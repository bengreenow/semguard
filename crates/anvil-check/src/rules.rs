//! Rules: `.anvil/rules/<rule>.dl`, a leading comment and datafox queries.
//!
//! Rules are parsed and checked against the relations anvil produces before anything is
//! extracted, so a typo fails the check instead of silently matching nothing.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use datafox::{Clause, Query, Term};
use rustc_hash::FxHashMap;

use crate::config::{Config, Severity};

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("reading {path}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}:{line}:{column}: {message}")]
    Parse {
        path: PathBuf,
        line: usize,
        column: usize,
        message: String,
    },
    #[error("{path}: {message}")]
    Invalid { path: PathBuf, message: String },
    #[error("anvil.toml names rule `{rule}`, but there is no {dir}/{rule}.dl")]
    Unknown { rule: String, dir: String },
}

/// A rule, ready to run.
#[derive(Debug, Clone)]
pub struct Rule {
    /// Its file's name without `.dl`.
    pub name: String,
    /// The leading comment's first paragraph.
    pub summary: String,
    /// The rest of the leading comment.
    pub help: String,
    pub severity: Severity,
    /// The rule's file, relative to the project root.
    pub path: PathBuf,
    pub queries: Vec<Query>,
    /// Every variable the queries name, in the order they first appear.
    pub variables: Vec<String>,
    /// Every relation the queries read.
    pub relations: Vec<String>,
}

/// The relations rules may name, with their arities.
#[derive(Debug, Clone)]
pub struct Relations(FxHashMap<&'static str, usize>);

impl Relations {
    /// The core relations and every frontend's.
    #[must_use]
    pub fn known() -> Self {
        Self(
            anvil_graph::CORE_RELATIONS
                .iter()
                .chain(anvil_rust::RELATIONS)
                .copied()
                .collect(),
        )
    }

    fn check(&self, query: &Query) -> Result<(), String> {
        for clause in query.clauses() {
            let atom = match &clause {
                Clause::Atom(atom) | Clause::Negated(atom) => atom,
                Clause::Builtin { .. } => continue,
            };
            match self.0.get(atom.predicate.as_str()) {
                Some(&arity) if arity == atom.args.len() => {}
                Some(&arity) => {
                    return Err(format!(
                        "`{}` takes {arity} arguments, not {}",
                        atom.predicate,
                        atom.args.len()
                    ));
                }
                None => {
                    let mut message = format!("there is no relation `{}`", atom.predicate);
                    if let Some(close) = self.closest(&atom.predicate) {
                        let _ = write!(message, " (did you mean `{close}`?)");
                    }
                    return Err(message);
                }
            }
        }
        Ok(())
    }

    fn closest(&self, name: &str) -> Option<&'static str> {
        self.0
            .keys()
            .map(|&known| (edit_distance(name, known), known))
            .filter(|(distance, _)| *distance <= 2)
            .min()
            .map(|(_, known)| known)
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, &cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != cb);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// Loads every rule in the project's rules directory, sorted by name. A missing directory
/// has no rules.
///
/// # Errors
/// If a rule can't be read or parsed, names a relation anvil doesn't produce, or
/// `anvil.toml` names a rule that doesn't exist.
pub fn load(root: &Path, config: &Config) -> Result<Vec<Rule>, RuleError> {
    let dir = root.join(&config.rules_dir);
    let relations = Relations::known();
    let mut rules = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return unknown_names(config, &rules).map(|()| rules);
        }
        Err(source) => return Err(RuleError::Read { path: dir, source }),
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "dl"))
        .collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let source = std::fs::read_to_string(&path).map_err(|source| RuleError::Read {
            path: path.clone(),
            source,
        })?;
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        rules.push(parse(
            &name,
            &relative,
            &source,
            config.severity(&name),
            &relations,
        )?);
    }
    unknown_names(config, &rules)?;
    Ok(rules)
}

fn unknown_names(config: &Config, rules: &[Rule]) -> Result<(), RuleError> {
    let mut named: Vec<&String> = config.severities.keys().collect();
    named.sort();
    for rule in named {
        if !rules.iter().any(|known| &known.name == rule) {
            return Err(RuleError::Unknown {
                rule: rule.clone(),
                dir: config.rules_dir.display().to_string(),
            });
        }
    }
    Ok(())
}

/// Parses one rule's source.
///
/// # Errors
/// If it doesn't parse, or names a relation that isn't in `relations`.
pub fn parse(
    name: &str,
    path: &Path,
    source: &str,
    severity: Severity,
    relations: &Relations,
) -> Result<Rule, RuleError> {
    let (summary, help) = header(source);
    if source
        .lines()
        .all(|line| line.trim().is_empty() || line.trim_start().starts_with('%'))
    {
        return Err(RuleError::Invalid {
            path: path.to_path_buf(),
            message: "has no query".to_owned(),
        });
    }
    let queries = datafox::parse_queries(source).map_err(|err| parse_error(path, source, &err))?;
    for query in &queries {
        relations
            .check(query)
            .map_err(|message| RuleError::Invalid {
                path: path.to_path_buf(),
                message,
            })?;
    }
    let variables = variables(&queries);
    let read = read_relations(&queries);
    Ok(Rule {
        name: name.to_owned(),
        summary,
        help,
        severity,
        path: path.to_path_buf(),
        queries,
        variables,
        relations: read,
    })
}

fn parse_error(path: &Path, source: &str, err: &datafox::Error) -> RuleError {
    let (offset, message) = match err {
        datafox::Error::Parse { diagnostics } if !diagnostics.is_empty() => {
            let diagnostic = &diagnostics[0];
            let mut message = diagnostic.message.clone();
            if let Some(found) = &diagnostic.found {
                let _ = write!(message, ", found `{found}`");
            }
            (
                diagnostic.span.map_or(source.len(), |span| span.start),
                message,
            )
        }
        other => (0, other.to_string()),
    };
    let before = &source[..offset.min(source.len())];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |text| text.chars().count())
        + 1;
    RuleError::Parse {
        path: path.to_path_buf(),
        line,
        column,
        message,
    }
}

/// The leading `%` comment: its first paragraph, and the rest.
fn header(source: &str) -> (String, String) {
    let mut paragraphs: Vec<Vec<&str>> = vec![Vec::new()];
    for line in source.lines() {
        let trimmed = line.trim();
        let Some(text) = trimmed.strip_prefix('%') else {
            break;
        };
        let text = text.strip_prefix(' ').unwrap_or(text).trim_end();
        if text.is_empty() {
            if !paragraphs.last().is_some_and(Vec::is_empty) {
                paragraphs.push(Vec::new());
            }
        } else {
            paragraphs.last_mut().expect("never empty").push(text);
        }
    }
    let mut paragraphs = paragraphs
        .into_iter()
        .filter(|lines| !lines.is_empty())
        .map(|lines| lines.join(" "));
    let summary = paragraphs.next().unwrap_or_default();
    let help = paragraphs.collect::<Vec<_>>().join("\n\n");
    (summary, help)
}

/// The relations `queries` read, each once.
fn read_relations(queries: &[Query]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for query in queries {
        for clause in query.clauses() {
            if let Clause::Atom(atom) | Clause::Negated(atom) = &clause
                && !found.contains(&atom.predicate)
            {
                found.push(atom.predicate.clone());
            }
        }
    }
    found
}

fn variables(queries: &[Query]) -> Vec<String> {
    fn walk(term: &Term, found: &mut Vec<String>) {
        match term {
            Term::Var(name) if !found.contains(name) => found.push(name.clone()),
            Term::Call { args, .. } => args.iter().for_each(|arg| walk(arg, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for query in queries {
        for clause in query.clauses() {
            match &clause {
                Clause::Atom(atom) | Clause::Negated(atom) => {
                    atom.args.iter().for_each(|arg| walk(arg, &mut found));
                }
                Clause::Builtin { args, .. } => args.iter().for_each(|arg| walk(arg, &mut found)),
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(source: &str) -> Result<Rule, RuleError> {
        parse(
            "r",
            Path::new(".anvil/rules/r.dl"),
            source,
            Severity::Deny,
            &Relations::known(),
        )
    }

    #[test]
    fn the_leading_comment_is_the_summary_and_help() {
        let rule = rule(
            "% Modules must not depend\n% on each other in a cycle.\n%\n% Move what they share.\n%\n% Or merge them.\nscc(P, Scc, _), scc_member(Scc, M)\n",
        )
        .unwrap();
        assert_eq!(
            rule.summary,
            "Modules must not depend on each other in a cycle."
        );
        assert_eq!(rule.help, "Move what they share.\n\nOr merge them.");
        assert_eq!(rule.variables, ["P", "Scc", "M"]);
    }

    #[test]
    fn an_unknown_relation_is_an_error_with_a_suggestion() {
        let err = rule("refs(A, B, _, _, _)").unwrap_err().to_string();
        assert!(
            err.contains("there is no relation `refs` (did you mean `ref`?)"),
            "{err}"
        );
        let err = rule("ref(A, B)").unwrap_err().to_string();
        assert!(err.contains("`ref` takes 5 arguments, not 2"), "{err}");
    }

    #[test]
    fn a_parse_error_says_where() {
        let err = rule("% Broken.\nsymbol(S, K,").unwrap_err().to_string();
        assert!(err.starts_with(".anvil/rules/r.dl:2:"), "{err}");
    }

    #[test]
    fn a_rule_without_a_query_is_an_error() {
        assert!(matches!(
            rule("% Only words.\n"),
            Err(RuleError::Invalid { .. })
        ));
    }
}
