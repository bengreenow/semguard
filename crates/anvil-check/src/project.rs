//! A project: its root, configuration and rules, and checking it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anvil_cache::{FileCache, Home, Inputs};
use anvil_graph::{FactSet, Graph, core_facts};
use anvil_rust::FileStats;
use serde::{Deserialize, Serialize};

use crate::config::{Config, ConfigError, Severity};
use crate::evaluate::{EvalError, Store, Violation, evaluate};
use crate::rules::{Library, Rule, RuleError};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Rules(#[from] RuleError),
    #[error(transparent)]
    Workspace(#[from] anvil_rust::workspace::WorkspaceError),
    #[error(transparent)]
    Eval(#[from] EvalError),
}

/// The directory `start` is in that has an `anvil.toml`, or else an `.anvil` directory; else
/// `start` itself.
#[must_use]
pub fn find_root(start: &Path) -> PathBuf {
    let has = |marker: &str| {
        start
            .ancestors()
            .find(|dir| dir.join(marker).exists())
            .map(Path::to_path_buf)
    };
    has(crate::config::FILE)
        .or_else(|| has(".anvil"))
        .unwrap_or_else(|| start.to_path_buf())
}

/// Where per-file results are kept.
#[derive(Debug, Clone)]
pub enum CacheMode {
    /// In this home's cache, shared with every worktree of the project.
    Home(Home),
    /// Nowhere: everything is computed.
    Disabled,
}

/// A project, its configuration loaded and its rules parsed.
#[derive(Debug)]
pub struct Project {
    pub root: PathBuf,
    pub config: Config,
    /// The facts and rules every rule may use.
    pub library: Library,
    pub rules: Vec<Rule>,
}

/// How long each stage of a check took, in the order they ran.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stages(Vec<(String, Duration)>);

impl Stages {
    fn push(&mut self, stage: impl Into<String>, took: Duration) {
        self.0.push((stage.into(), took));
    }

    /// Runs `f` as the stage `stage`.
    fn time<T>(&mut self, stage: &'static str, f: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let value = f();
        self.push(stage, started.elapsed());
        value
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, Duration)> + '_ {
        self.0.iter().map(|(stage, took)| (stage.as_str(), *took))
    }

    fn sum(&self, prefix: &str) -> Duration {
        self.iter()
            .filter(|(stage, _)| stage.starts_with(prefix))
            .map(|(_, took)| took)
            .sum()
    }
}

/// A project's graph, and every fact rules see.
#[derive(Debug)]
pub struct Analysis {
    pub graph: Graph,
    pub facts: FactSet,
    pub files: FileStats,
    /// `cache.*` and `rust.*` (extracting), then `derive`.
    pub stages: Stages,
}

/// What a report says about a rule that ran.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleInfo {
    pub name: String,
    pub severity: Severity,
    pub summary: String,
    pub help: String,
    /// The rule's file, relative to the project root.
    pub path: PathBuf,
}

impl RuleInfo {
    fn of(rule: &Rule) -> Self {
        Self {
            name: rule.name.clone(),
            severity: rule.severity,
            summary: rule.summary.clone(),
            help: rule.help.clone(),
            path: rule.path.clone(),
        }
    }
}

/// What checking found.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub violations: Vec<Violation>,
    /// The rules that ran.
    pub rules: Vec<RuleInfo>,
    pub files: FileStats,
    pub symbols: usize,
    pub facts: usize,
    /// The analysis's stages, then `store` (the facts rules read), `library` (its relations
    /// they read), and `evaluate.<rule>` for each rule.
    pub stages: Stages,
}

impl Report {
    #[must_use]
    pub fn count(&self, severity: Severity) -> usize {
        self.violations
            .iter()
            .filter(|violation| violation.severity == severity)
            .count()
    }

    /// Whether the check passed: no rule that denies has a violation.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.count(Severity::Deny) == 0
    }

    #[must_use]
    pub fn total(&self) -> Duration {
        self.stages.sum("")
    }

    /// Opening the cache, reading and resolving the project, and saving the cache.
    #[must_use]
    pub fn extract(&self) -> Duration {
        self.stages.sum("cache.") + self.stages.sum("rust.")
    }

    /// Lifting, cycles and the core relations.
    #[must_use]
    pub fn derive(&self) -> Duration {
        self.stages.sum("derive")
    }

    /// Loading the facts rules read, evaluating the library, and running the rules.
    #[must_use]
    pub fn evaluate(&self) -> Duration {
        self.stages.sum("store") + self.stages.sum("library") + self.stages.sum("evaluate")
    }
}

impl Project {
    /// Loads the project at `root`: its configuration, then its rules, so a broken rule
    /// fails before any work. What it reads, it reads through `inputs`.
    ///
    /// # Errors
    /// If the configuration or a rule is invalid.
    pub fn open(root: &Path, inputs: &Inputs) -> Result<Self, Error> {
        let config = Config::load(root, inputs)?;
        let library = Library::load(root, &config, inputs)?;
        let rules = crate::rules::load(root, &config, &library, inputs)?;
        Ok(Self {
            root: root.to_path_buf(),
            config,
            library,
            rules,
        })
    }

    /// Extracts the project's graph and every fact rules see, reading the project through
    /// `inputs`.
    ///
    /// # Errors
    /// If a manifest can't be read.
    pub fn analyze(&self, cache: &CacheMode, inputs: &Inputs) -> Result<Analysis, Error> {
        let mut stages = Stages::default();
        let key = anvil_cache::extractor_key(anvil_rust::EXTRACTOR.0, anvil_rust::EXTRACTOR.1);
        let files = match cache {
            CacheMode::Home(home) => {
                let configured = self.config.project_id.as_deref();
                let id = stages.time("cache.project_id", || {
                    home.project_id(&self.root, configured)
                });
                stages.time("cache.open", || {
                    FileCache::open(home, &id, &self.root, &key)
                })
            }
            CacheMode::Disabled => FileCache::disabled(),
        };
        let excluded = |path: &str| self.config.excludes(path);
        let rust = anvil_rust::analyze(&self.root, &files, &excluded, inputs)?;
        stages.push("rust.workspace", rust.stages.workspace);
        stages.push("rust.load", rust.stages.load);
        stages.push("rust.resolve", rust.stages.resolve);
        stages.time("cache.save", || files.save());

        let facts = stages.time("derive", || {
            let mut facts = core_facts(&rust.graph).facts;
            facts.extend(rust.facts);
            facts
        });
        Ok(Analysis {
            graph: rust.graph,
            facts,
            files: rust.files,
            stages,
        })
    }

    /// Runs the rules against an analysis.
    ///
    /// # Errors
    /// If a rule can't be evaluated.
    pub fn evaluate(&self, analysis: &Analysis) -> Result<Report, Error> {
        let mut stages = analysis.stages.clone();
        let running: Vec<&Rule> = self
            .rules
            .iter()
            .filter(|rule| rule.severity != Severity::Off)
            .collect();
        let mut store = stages.time("store", || Store::new(&analysis.facts, &running));
        stages.time("library", || {
            store.evaluate_library(&self.library, &running)
        })?;
        let evaluated = evaluate(&self.rules, &store)?;
        for (rule, took) in evaluated.took {
            stages.push(format!("evaluate.{rule}"), took);
        }
        let violations = evaluated.violations;
        // Nothing waits for the store to be freed.
        std::thread::spawn(move || drop(store));
        Ok(Report {
            violations,
            rules: self
                .rules
                .iter()
                .filter(|rule| rule.severity != Severity::Off)
                .map(RuleInfo::of)
                .collect(),
            files: analysis.files,
            symbols: analysis.graph.len(),
            facts: analysis.facts.len(),
            stages,
        })
    }

    /// Analyzes the project and runs its rules.
    ///
    /// # Errors
    /// As [`Self::analyze`] and [`Self::evaluate`].
    pub fn check(&self, cache: &CacheMode, inputs: &Inputs) -> Result<Report, Error> {
        let analysis = self.analyze(cache, inputs)?;
        let report = self.evaluate(&analysis);
        // Nothing waits for the graph and its facts to be freed, one allocation at a time.
        std::thread::spawn(move || drop(analysis));
        report
    }
}
