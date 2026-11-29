//! Rules that read a file's syntax (RFD0005 for TypeScript, RFD0008 for Rust), checked
//! one file at a time: such a rule sees that file's facts alone, and what it finds is
//! kept, never the syntax. A file's syntax means nothing outside it; what files share is
//! the project's other facts, which rules of the project join.

use rayon::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anvil_cache::Digest;
use anvil_graph::FactSet;
use anvil_lang_ts::{Extraction, Syntax};
use datafox::{DatafoxEnvironment, PlanningCache};
use serde::{Deserialize, Serialize};

use crate::evaluate::{Binding, EvalError, Site, Status, Store, Violation};
use crate::rules::{Language, Library, Rule, Scope};

/// One answer to a rule, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The answer's variables, in the order the rule names them.
    pub bindings: Vec<(String, Binding)>,
    pub site: Option<Site>,
}

/// The rules of a check that read one file at a time, and the library they read.
pub struct FileChecks<'a> {
    library: &'a Library,
    rules: Vec<&'a Rule>,
    /// What every file is evaluated in: its planning cache plans each body once.
    environment: DatafoxEnvironment,
    /// Each rule's key: what it finds in a file is kept under it.
    keys: Vec<String>,
    /// How long the library took, then each rule, over every file, in nanoseconds.
    took: Vec<AtomicU64>,
}

impl<'a> FileChecks<'a> {
    /// The checks of those of `rules` that read one `language` file at a time, in files
    /// extracted by this version of its extractor.
    #[must_use]
    pub fn new(library: &'a Library, rules: &[&'a Rule], language: Language) -> Self {
        let extractor = match language {
            Language::TypeScript => anvil_lang_ts::extractor_key(),
            Language::Rust => anvil_lang_rust::extractor_key(),
            Language::Swift => anvil_lang::extractor_key::<anvil_lang_swift::Swift>(),
            Language::CSharp => anvil_lang::extractor_key::<anvil_lang_csharp::CSharp>(),
            Language::Python => anvil_lang::extractor_key::<anvil_lang_python::Python>(),
            Language::Grammar(grammar) => grammar.extractor_key(),
        };
        let rules: Vec<&Rule> = rules
            .iter()
            .copied()
            .filter(|rule| rule.scope == Scope::File(language))
            .collect();
        let keys = rules
            .iter()
            .map(|rule| Digest::of_parts([rule.digest.as_ref(), extractor.as_bytes()]).to_string())
            .collect();
        let took = (0..=rules.len()).map(|_| AtomicU64::new(0)).collect();
        let environment = DatafoxEnvironment::builder()
            .with_planning_cache(PlanningCache::unbounded())
            .build();
        Self {
            library,
            rules,
            environment,
            keys,
            took,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Whether files are extracted with their syntax: if a rule checks them.
    #[must_use]
    pub fn syntax(&self) -> Syntax {
        if self.is_empty() {
            Syntax::Unwanted
        } else {
            Syntax::Wanted
        }
    }

    /// How files are extracted for these checks: with their syntax if one reads it.
    #[must_use]
    pub fn extraction(&self) -> Extraction {
        Extraction {
            syntax: self.syntax(),
        }
    }

    /// Each rule's key, in the order [`Self::check`] answers them.
    #[must_use]
    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    /// The rule whose key `key` is.
    #[must_use]
    pub fn rule_of(&self, key: &str) -> Option<&'a Rule> {
        let at = self.keys.iter().position(|known| known == key)?;
        Some(self.rules[at])
    }

    /// What each rule finds in `facts`, one file's, in the order of [`Self::keys`].
    ///
    /// # Errors
    /// If the library or a rule can't be evaluated.
    pub fn check(&self, facts: &FactSet) -> Result<Vec<Vec<Answer>>, EvalError> {
        if std::env::var_os("ANVIL_FAST").is_some()
            && let Some(found) = self.check_fast(facts)
        {
            return Ok(found);
        }
        let started = Instant::now();
        let mut store =
            Store::new(facts, &self.rules, None).with_environment(self.environment.clone());
        store.evaluate_library(self.library, &self.rules)?;
        self.add(0, started);
        // Each rule reads the store, and none writes it: a file's rules run at once, as
        // files do, so a turn that changed one file waits for its slowest rule.
        let store = &store;
        if std::env::var_os("ANVIL_SERIAL").is_some() {
            return self
                .rules
                .iter()
                .enumerate()
                .map(|(at, rule)| {
                    let started = Instant::now();
                    let answers = store
                        .answers(rule)?
                        .into_iter()
                        .map(|bindings| Answer {
                            site: store.site(&bindings),
                            bindings,
                        })
                        .collect();
                    self.add(at + 1, started);
                    Ok(answers)
                })
                .collect();
        }
        self.rules
            .par_iter()
            .enumerate()
            .map(|(at, rule)| {
                let started = Instant::now();
                let answers = store
                    .answers(rule)?
                    .into_iter()
                    .map(|bindings| Answer {
                        site: store.site(&bindings),
                        bindings,
                    })
                    .collect();
                self.add(at + 1, started);
                Ok(answers)
            })
            .collect()
    }

    /// Spike: [`Self::check`] by anvil-fast; `None` if a rule can't be planned by it.
    fn check_fast(&self, facts: &FactSet) -> Option<Vec<Vec<Answer>>> {
        use anvil_fast::{Db, Env, Symbols, Val};
        let started = Instant::now();
        let read: rustc_hash::FxHashSet<&str> =
            self.rules.iter().flat_map(|r| r.relations.iter().map(String::as_str)).collect();
        let wanted: rustc_hash::FxHashSet<String> = self
            .rules
            .iter()
            .flat_map(|rule| {
                let own = rule.program.rules.iter().flat_map(|r| r.body.iter()).cloned();
                own.chain(rule.queries.iter().flat_map(datafox::Query::clauses))
                    .filter_map(|c| match c {
                        datafox::Clause::Atom(a) | datafox::Clause::Negated(a) => Some(a.predicate),
                        datafox::Clause::Builtin { .. } => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut symbols = Symbols::default();
        let base = Db::of_facts_read(facts, &mut symbols, &|r| read.contains(r));
        let mut env = Env::new(symbols);
        let lib = anvil_fast::evaluate(&self.library.program, &base, &mut env, Some(&wanted)).ok()?;
        self.add(0, started);
        let definitions: rustc_hash::FxHashMap<&str, Site> = facts
            .get("defined_at")
            .iter()
            .filter_map(|row| match row.as_slice() {
                [anvil_graph::FactValue::Str(s), anvil_graph::FactValue::Str(f), anvil_graph::FactValue::Int(l)] => {
                    Some((&**s, Site { file: f.to_string(), line: u32::try_from(*l).unwrap_or(0) }))
                }
                _ => None,
            })
            .collect();
        let mut found = Vec::with_capacity(self.rules.len());
        for (at, rule) in self.rules.iter().enumerate() {
            let started = Instant::now();
            let own = anvil_fast::evaluate(&rule.program, &lib, &mut env, None).ok()?;
            let answers = anvil_fast::answers(&rule.queries, &rule.variables, &own, &mut env).ok()?;
            let answers = answers
                .into_iter()
                .map(|row| {
                    let bindings: Vec<(String, Binding)> = row
                        .into_iter()
                        .map(|(name, v)| {
                            let b = match v {
                                Val::Int(n) => Binding::Int(n),
                                Val::Sym(s) => Binding::Str(env.symbols.text(s).to_owned()),
                            };
                            (name, b)
                        })
                        .collect();
                    let named = |n: &str| bindings.iter().find(|(v, _)| v == n).map(|(_, b)| b);
                    let site = match (named("File"), named("Line")) {
                        (Some(Binding::Str(file)), Some(Binding::Int(line))) => Some(Site {
                            file: file.clone(),
                            line: u32::try_from(*line).unwrap_or(0),
                        }),
                        _ => bindings.iter().find_map(|(_, b)| match b {
                            Binding::Str(s) => definitions.get(s.as_str()).cloned(),
                            Binding::Int(_) => None,
                        }),
                    };
                    Answer { bindings, site }
                })
                .collect();
            found.push(answers);
            self.add(at + 1, started);
        }
        Some(found)
    }

    fn add(&self, at: usize, started: Instant) {
        let nanos = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.took[at].fetch_add(nanos, Ordering::Relaxed);
    }

    /// How long the library and each rule took, over every file checked: `files.library`,
    /// then `files.<rule>`. Files are checked at once, so these are the time of all of
    /// them, not how long a check waited.
    #[must_use]
    pub fn took(&self) -> Vec<(String, Duration)> {
        let names = std::iter::once("library").chain(self.rules.iter().map(|r| r.name.as_str()));
        names
            .zip(&self.took)
            .map(|(name, took)| {
                let nanos = took.load(Ordering::Relaxed);
                (format!("files.{name}"), Duration::from_nanos(nanos))
            })
            .collect()
    }
}

/// What the rules that read one file at a time found, by rule's name.
#[derive(Debug, Clone, Default)]
pub struct Checked {
    pub found: Vec<(String, Answer)>,
    /// As [`FileChecks::took`].
    pub took: Vec<(String, Duration)>,
}

impl Checked {
    /// Adds what `other` found, and how long it took.
    pub fn extend(&mut self, other: Self) {
        self.found.extend(other.found);
        self.took.extend(other.took);
    }

    /// What those of `rules` found, as violations.
    #[must_use]
    pub fn violations(&self, rules: &[&Rule]) -> Vec<Violation> {
        let by_name: rustc_hash::FxHashMap<&str, &Rule> = rules
            .iter()
            .map(|rule| (rule.name.as_str(), *rule))
            .collect();
        self.found
            .iter()
            .filter_map(|(name, answer)| {
                let rule = by_name.get(name.as_str())?;
                Some(Violation {
                    rule: name.clone(),
                    severity: rule.severity,
                    summary: rule.summary.clone(),
                    site: answer.site.clone(),
                    bindings: answer.bindings.clone(),
                    status: Status::New,
                })
            })
            .collect()
    }

    /// Adds what each of `checks`' rules found in one file, in the order of its keys.
    pub fn add(&mut self, checks: &FileChecks<'_>, found: Vec<Vec<Answer>>) {
        for (rule, answers) in checks.rules.iter().zip(found) {
            for answer in answers {
                self.found.push((rule.name.clone(), answer));
            }
        }
    }
}

/// An answer as it's kept: postcard can't read [`Binding`]'s untagged form back.
#[derive(Serialize, Deserialize)]
struct Kept {
    bindings: Vec<(String, KeptBinding)>,
    site: Option<(String, u32)>,
}

#[derive(Serialize, Deserialize)]
enum KeptBinding {
    Str(String),
    Int(i64),
}

/// `answers` as they're kept: nothing for none.
#[must_use]
pub fn encode(answers: &[Answer]) -> Vec<u8> {
    if answers.is_empty() {
        return Vec::new();
    }
    let kept: Vec<Kept> = answers
        .iter()
        .map(|answer| Kept {
            bindings: answer
                .bindings
                .iter()
                .map(|(name, value)| {
                    let value = match value {
                        Binding::Str(text) => KeptBinding::Str(text.clone()),
                        Binding::Int(number) => KeptBinding::Int(*number),
                    };
                    (name.clone(), value)
                })
                .collect(),
            site: answer.site.as_ref().map(|s| (s.file.clone(), s.line)),
        })
        .collect();
    postcard::to_stdvec(&kept).unwrap_or_default()
}

/// The answers [`encode`] kept as `bytes`; none if they can't be read.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Vec<Answer>> {
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let kept: Vec<Kept> = postcard::from_bytes(bytes).ok()?;
    let answers = kept
        .into_iter()
        .map(|kept| Answer {
            bindings: kept
                .bindings
                .into_iter()
                .map(|(name, value)| {
                    let value = match value {
                        KeptBinding::Str(text) => Binding::Str(text),
                        KeptBinding::Int(number) => Binding::Int(number),
                    };
                    (name, value)
                })
                .collect(),
            site: kept.site.map(|(file, line)| Site { file, line }),
        })
        .collect();
    Some(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_kept_and_read_back() {
        let answers = vec![Answer {
            bindings: vec![
                ("File".to_owned(), Binding::Str("src/a.ts".to_owned())),
                ("Line".to_owned(), Binding::Int(3)),
            ],
            site: Some(Site {
                file: "src/a.ts".to_owned(),
                line: 3,
            }),
        }];
        assert_eq!(decode(&encode(&answers)), Some(answers));
        assert_eq!(encode(&[]).len(), 0, "nothing found is kept as nothing");
        assert_eq!(decode(&[]), Some(Vec::new()));
        assert_eq!(decode(b"\xff\xff"), None);
    }
}
