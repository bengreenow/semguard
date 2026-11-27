//! Violations a project already had, which don't fail a check: those a base revision has
//! too (`anvil check --base`), and those its baseline accepts (`.anvil/baseline.json`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anvil_cache::Inputs;
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::evaluate::{Binding, Status, Violation};

/// What a violation is, wherever it is: its rule, and every binding but `File` and `Line`,
/// so a violation that moved is the same one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Identity {
    pub rule: String,
    pub bindings: BTreeMap<String, Binding>,
}

impl Identity {
    #[must_use]
    pub fn of(violation: &Violation) -> Self {
        Self {
            rule: violation.rule.clone(),
            bindings: violation
                .bindings
                .iter()
                .filter(|(name, _)| name != "File" && name != "Line")
                .cloned()
                .collect(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BaselineError {
    #[error("reading {path}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{path}: version {found}, but this anvil reads version {VERSION}")]
    Version { path: PathBuf, found: u32 },
}

/// The baseline file's format version.
const VERSION: u32 = 1;

/// Violations a project accepts, by identity, with how many of each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Baseline(BTreeMap<Identity, usize>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    violations: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    rule: String,
    bindings: BTreeMap<String, Binding>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    count: usize,
}

const fn one() -> usize {
    1
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's `skip_serializing_if` passes a reference"
)]
const fn is_one(count: &usize) -> bool {
    *count == 1
}

impl Baseline {
    /// The project's baseline; none if it has no baseline file.
    ///
    /// # Errors
    /// If the file can't be read or isn't a baseline this anvil reads.
    pub fn load(root: &Path, config: &Config, inputs: &Inputs) -> Result<Self, BaselineError> {
        let path = root.join(&config.baseline);
        let text = match inputs.read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => return Err(BaselineError::Read { path, source }),
        };
        let file: File = serde_json::from_str(&text).map_err(|source| BaselineError::Parse {
            path: path.clone(),
            source,
        })?;
        if file.version != VERSION {
            return Err(BaselineError::Version {
                path,
                found: file.version,
            });
        }
        let mut baseline = Self::default();
        for entry in file.violations {
            *baseline
                .0
                .entry(Identity {
                    rule: entry.rule,
                    bindings: entry.bindings,
                })
                .or_default() += entry.count;
        }
        Ok(baseline)
    }

    /// A baseline accepting `violations`.
    #[must_use]
    pub fn of<'a>(violations: impl IntoIterator<Item = &'a Violation>) -> Self {
        let mut baseline = Self::default();
        for violation in violations {
            *baseline.0.entry(Identity::of(violation)).or_default() += 1;
        }
        baseline
    }

    /// The baseline file's contents: sorted, so it diffs well.
    #[must_use]
    pub fn to_json(&self) -> String {
        let file = File {
            version: VERSION,
            violations: self
                .0
                .iter()
                .map(|(identity, &count)| Entry {
                    rule: identity.rule.clone(),
                    bindings: identity.bindings.clone(),
                    count,
                })
                .collect(),
        };
        let mut json = serde_json::to_string_pretty(&file).expect("a baseline serializes");
        json.push('\n');
        json
    }

    /// How many violations it accepts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.values().sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Violations a baseline accepts that a check no longer found: the baseline can drop them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    #[serde(flatten)]
    pub identity: Identity,
    pub count: usize,
}

/// Marks the violations the base also has as existing, then those the baseline accepts as
/// baselined, as many of each identity as the base or baseline has. Returns what the
/// baseline accepts that wasn't found.
pub fn classify(
    violations: &mut [Violation],
    base: Option<&[Violation]>,
    baseline: &Baseline,
) -> Vec<Gone> {
    let mut in_base: BTreeMap<Identity, usize> = BTreeMap::new();
    for violation in base.unwrap_or_default() {
        *in_base.entry(Identity::of(violation)).or_default() += 1;
    }
    let mut accepted = baseline.0.clone();
    for violation in violations.iter_mut() {
        let identity = Identity::of(violation);
        if take(&mut in_base, &identity) {
            violation.status = Status::Existing;
        } else if take(&mut accepted, &identity) {
            violation.status = Status::Baselined;
        }
    }
    accepted
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(identity, count)| Gone { identity, count })
        .collect()
}

/// Takes one of `identity` from `counts`, if there is one.
fn take(counts: &mut BTreeMap<Identity, usize>, identity: &Identity) -> bool {
    match counts.get_mut(identity) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluate::Site;
    use crate::severity::Severity;

    fn violation(rule: &str, symbol: &str, line: i64) -> Violation {
        Violation {
            rule: rule.to_owned(),
            severity: Severity::Deny,
            summary: String::new(),
            site: Some(Site {
                file: "src/lib.rs".to_owned(),
                line: u32::try_from(line).unwrap(),
            }),
            bindings: vec![
                ("S".to_owned(), Binding::Str(symbol.to_owned())),
                ("File".to_owned(), Binding::Str("src/lib.rs".to_owned())),
                ("Line".to_owned(), Binding::Int(line)),
            ],
            status: Status::New,
        }
    }

    #[test]
    fn a_violation_that_moved_is_the_same_one() {
        assert_eq!(
            Identity::of(&violation("r", "a", 3)),
            Identity::of(&violation("r", "a", 30))
        );
        assert_ne!(
            Identity::of(&violation("r", "a", 3)),
            Identity::of(&violation("r", "b", 3))
        );
    }

    #[test]
    fn the_base_and_the_baseline_each_accept_as_many_as_they_have() {
        let mut now = vec![
            violation("r", "a", 1),
            violation("r", "a", 2),
            violation("r", "b", 3),
            violation("r", "c", 4),
        ];
        let base = [violation("r", "a", 10)];
        let baseline = Baseline::of(&[violation("r", "b", 0), violation("r", "gone", 0)]);
        let gone = classify(&mut now, Some(&base), &baseline);
        let statuses: Vec<Status> = now.iter().map(|v| v.status).collect();
        assert_eq!(
            statuses,
            [
                Status::Existing,
                Status::New,
                Status::Baselined,
                Status::New
            ]
        );
        assert_eq!(gone.len(), 1);
        assert_eq!(
            gone[0].identity.bindings["S"],
            Binding::Str("gone".to_owned())
        );
    }

    #[test]
    fn a_baseline_reads_what_it_writes() {
        let baseline = Baseline::of(&[violation("r", "a", 1), violation("r", "a", 2)]);
        let json = baseline.to_json();
        assert!(json.contains("\"count\": 2"), "{json}");
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".anvil")).unwrap();
        std::fs::write(tmp.path().join(".anvil/baseline.json"), &json).unwrap();
        let config = Config::load(tmp.path(), &Inputs::new()).unwrap();
        let read = Baseline::load(tmp.path(), &config, &Inputs::new()).unwrap();
        assert_eq!(read, baseline);
        assert_eq!(read.len(), 2);
    }
}
