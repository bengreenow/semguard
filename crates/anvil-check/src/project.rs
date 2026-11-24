//! A project: its root, configuration and rules, and checking it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anvil_cache::{FileCache, Home, ProjectId};
use anvil_graph::{FactSet, Graph, core_facts};
use anvil_rust::FileStats;

use crate::config::{Config, ConfigError, Severity};
use crate::evaluate::{EvalError, Store, Violation, evaluate};
use crate::rules::{Rule, RuleError};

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
    pub rules: Vec<Rule>,
}

/// A project's graph, and every fact rules see.
#[derive(Debug)]
pub struct Analysis {
    pub graph: Graph,
    pub facts: FactSet,
    pub files: FileStats,
    /// Reading, extracting and resolving.
    pub extract: Duration,
    /// Lifting, cycles and the core relations.
    pub derive: Duration,
}

/// What a report says about a rule that ran.
#[derive(Debug, Clone)]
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
#[derive(Debug)]
pub struct Report {
    pub violations: Vec<Violation>,
    /// The rules that ran.
    pub rules: Vec<RuleInfo>,
    pub files: FileStats,
    pub symbols: usize,
    pub facts: usize,
    pub extract: Duration,
    pub derive: Duration,
    pub evaluate: Duration,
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
        self.extract + self.derive + self.evaluate
    }
}

impl Project {
    /// Loads the project at `root`: its configuration, then its rules, so a broken rule
    /// fails before any work.
    ///
    /// # Errors
    /// If the configuration or a rule is invalid.
    pub fn open(root: &Path) -> Result<Self, Error> {
        let config = Config::load(root)?;
        let rules = crate::rules::load(root, &config)?;
        Ok(Self {
            root: root.to_path_buf(),
            config,
            rules,
        })
    }

    /// The project's cache id.
    #[must_use]
    pub fn id(&self) -> ProjectId {
        ProjectId::discover(&self.root, self.config.project_id.as_deref())
    }

    /// Extracts the project's graph and every fact rules see.
    ///
    /// # Errors
    /// If a manifest can't be read.
    pub fn analyze(&self, cache: &CacheMode) -> Result<Analysis, Error> {
        let started = Instant::now();
        let key = anvil_cache::extractor_key(anvil_rust::EXTRACTOR.0, anvil_rust::EXTRACTOR.1);
        let files = match cache {
            CacheMode::Home(home) => FileCache::open(home, &self.id(), &self.root, &key),
            CacheMode::Disabled => FileCache::disabled(),
        };
        let excluded = |path: &str| self.config.excludes(path);
        let rust = anvil_rust::analyze(&self.root, &files, &excluded)?;
        files.save();
        let extract = started.elapsed();

        let started = Instant::now();
        let core = core_facts(&rust.graph);
        let mut facts = core.facts;
        facts.extend(rust.facts);
        Ok(Analysis {
            graph: rust.graph,
            facts,
            files: rust.files,
            extract,
            derive: started.elapsed(),
        })
    }

    /// Runs the rules against an analysis.
    ///
    /// # Errors
    /// If a rule can't be evaluated.
    pub fn evaluate(&self, analysis: &Analysis) -> Result<Report, Error> {
        let started = Instant::now();
        let relations = self
            .rules
            .iter()
            .filter(|rule| rule.severity != Severity::Off)
            .flat_map(|rule| rule.relations.iter().map(String::as_str));
        let store = Store::new(&analysis.facts, relations);
        let violations = evaluate(&self.rules, &store)?;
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
            extract: analysis.extract,
            derive: analysis.derive,
            evaluate: started.elapsed(),
        })
    }

    /// Analyzes the project and runs its rules.
    ///
    /// # Errors
    /// As [`Self::analyze`] and [`Self::evaluate`].
    pub fn check(&self, cache: &CacheMode) -> Result<Report, Error> {
        let analysis = self.analyze(cache)?;
        self.evaluate(&analysis)
    }
}
