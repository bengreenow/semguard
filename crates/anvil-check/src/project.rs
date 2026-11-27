//! A project: its root, configuration and rules, and checking it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anvil_cache::{Base, FileCache, Home, Inputs};
use anvil_graph::{FactSet, Graph, REFERENCE_RELATIONS, core_facts_of};
use anvil_lang::Frontend;
use anvil_lang_csharp::CSharp;
use anvil_lang_python::Python;
use anvil_lang_rust::{FileStats, MethodCallSite};
use anvil_lang_swift::Swift;
use anvil_lang_ts::{Extraction, Syntax};
use anvil_store::{FactDb, StoreError};

use crate::files::{Checked, FileChecks};
use crate::rules::{Language, Scope};
use serde::{Deserialize, Serialize};

use crate::compare::{Baseline, BaselineError, Gone, classify};
use crate::config::{Config, ConfigError};
use crate::evaluate::{Databases, EvalError, Status, Store, Violation, evaluate};
use crate::rules::{Library, Rule, RuleError};
use crate::severity::Severity;
use crate::store::Facts;
use crate::summarized::Summarizes;
use crate::{syntax_files, types, typescript};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Rules(#[from] RuleError),
    #[error(transparent)]
    Workspace(#[from] anvil_lang_rust::workspace::WorkspaceError),
    #[error(transparent)]
    Eval(#[from] EvalError),
    #[error(transparent)]
    Baseline(#[from] BaselineError),
    #[error(transparent)]
    Base(#[from] anvil_cache::BaseError),
    #[error("type facts: {0}")]
    Types(#[from] anvil_scip::ScipError),
    #[error("the fact database: {0}")]
    Store(#[from] StoreError),
    #[error(transparent)]
    Sync(#[from] typescript::SyncError),
    #[error("reading {path}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// The directory `start` is in that has an `anvil.toml`, or else an `.anvil` directory; else
/// `start` itself.
#[must_use]
pub fn find_root(start: &Path) -> PathBuf {
    project_root(start).unwrap_or_else(|| start.to_path_buf())
}

/// The nearest directory from `start` up with an anvil.toml, else with an .anvil
/// directory; `None` if `start` isn't in an anvil project.
#[must_use]
pub fn project_root(start: &Path) -> Option<PathBuf> {
    let has = |marker: &str| {
        start
            .ancestors()
            .find(|dir| dir.join(marker).exists())
            .map(Path::to_path_buf)
    };
    has(crate::config::FILE).or_else(|| has(".anvil"))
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
    /// The rust-analyzer to run for type facts, if the person named one
    /// (`ANVIL_RUST_ANALYZER`, or one on their `PATH`): the server's is its client's.
    pub rust_analyzer: Option<PathBuf>,
    pub config: Config,
    /// The facts and rules every rule may use.
    pub library: Library,
    pub rules: Vec<Rule>,
    /// The violations it accepts: its baseline.
    pub baseline: Baseline,
}

/// How long each stage of a check took, in the order they ran.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stages(Vec<(String, Duration)>);

impl Stages {
    fn push(&mut self, stage: impl Into<String>, took: Duration) {
        self.0.push((stage.into(), took));
    }

    fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    /// Runs `f` as the stage `stage`.
    fn time<T>(&mut self, stage: impl Into<String>, f: impl FnOnce() -> T) -> T {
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
    /// The facts in memory: Rust's, and TypeScript's without a cache.
    pub facts: FactSet,
    /// TypeScript's facts, with a cache.
    pub db: Option<Arc<FactDb>>,
    /// What the rules that read one file at a time found in the project's files.
    pub checked: Checked,
    pub files: FileStats,
    /// `cache.*`, `rust.*` and `ts.*` (extracting), then `derive`.
    pub stages: Stages,
}

impl Analysis {
    /// The databases rules read besides the facts in memory, with `base`'s as its.
    #[must_use]
    pub fn databases(&self, base: Option<&Self>) -> Databases {
        Databases {
            now: self.db.as_ref().map(|db| db.reader()),
            base: base.and_then(|base| base.db.as_ref()).map(|db| db.reader()),
        }
    }

    /// How many symbols and facts the analysis has, in memory and in its database.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn counts(&self) -> Result<(usize, usize), StoreError> {
        let (mut symbols, mut facts) = (self.facts.get("symbol").len(), self.facts.len());
        if let Some(db) = &self.db {
            symbols += db.count_rows("symbol")?;
            facts += db.count()?;
        }
        Ok((symbols, facts))
    }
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

/// The base revision a check compared against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseInfo {
    pub revision: String,
    pub commit: String,
}

/// Where a check's times go: its stages, and each rule's.
struct Timed {
    stages: Stages,
    by_rule: Stages,
}

/// What checking found.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub violations: Vec<Violation>,
    /// The rules that ran.
    pub rules: Vec<RuleInfo>,
    /// Rules that read a base revision's relations, not run without one.
    #[serde(default)]
    pub skipped: Vec<String>,
    /// The base revision the check compared against, if any.
    #[serde(default)]
    pub base: Option<BaseInfo>,
    /// What the baseline accepts that the check no longer found.
    #[serde(default)]
    pub gone: Vec<Gone>,
    pub files: FileStats,
    pub symbols: usize,
    pub facts: usize,
    /// The analysis's stages, then `store` (the facts rules read), `library` (its relations
    /// they read), and `evaluate` (the rules).
    pub stages: Stages,
    /// How long each rule took (`base.<rule>` against the base). The rules run at once, so
    /// these overlap: they aren't stages.
    #[serde(default)]
    pub by_rule: Stages,
}

impl Report {
    /// How many new violations rules of `severity` have.
    #[must_use]
    pub fn count(&self, severity: Severity) -> usize {
        self.violations
            .iter()
            .filter(|violation| violation.severity == severity && violation.status == Status::New)
            .count()
    }

    /// How many violations have `status`.
    #[must_use]
    pub fn count_status(&self, status: Status) -> usize {
        self.violations
            .iter()
            .filter(|violation| violation.status == status)
            .count()
    }

    /// Whether the check passed: no rule that denies has a new violation.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.count(Severity::Deny) == 0
    }

    #[must_use]
    pub fn total(&self) -> Duration {
        self.stages.sum("")
    }

    /// Opening the cache, reading and resolving the project (its Rust and its TypeScript,
    /// with the fact database brought up to date), and saving the cache.
    #[must_use]
    pub fn extract(&self) -> Duration {
        self.stages.sum("cache.")
            + self.stages.sum("rust.")
            + self.stages.sum("swift.")
            + self.stages.sum("csharp.")
            + self.stages.sum("python.")
            + self.stages.sum("ts.")
    }

    /// Type facts: running rust-analyzer, or reading what it found last time.
    #[must_use]
    pub fn types(&self) -> Duration {
        self.stages.sum("types")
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

    /// Analyzing the base revision and running the rules against it alone.
    #[must_use]
    pub fn base(&self) -> Duration {
        self.stages.sum("base.")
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
        let baseline = Baseline::load(root, &config, inputs)?;
        Ok(Self {
            root: root.to_path_buf(),
            rust_analyzer: anvil_cache::rust_analyzer_from_env(),
            config,
            library,
            rules,
            baseline,
        })
    }

    /// Extracts the project's graph and every fact rules see, reading the project through
    /// `inputs`.
    ///
    /// # Errors
    /// If a manifest can't be read.
    pub fn analyze(&self, cache: &CacheMode, inputs: &Inputs) -> Result<Analysis, Error> {
        let running: Vec<&Rule> = self
            .running()
            .into_iter()
            .filter(|rule| !rule.needs_base())
            .collect();
        self.analyze_for(cache, inputs, &running)
    }

    /// Analyzes the project for the running rules, with every core and Rust relation: what
    /// `anvil facts` prints.
    ///
    /// # Errors
    /// As [`Self::analyze`].
    pub fn analyze_all(&self, cache: &CacheMode, inputs: &Inputs) -> Result<Analysis, Error> {
        let running = self.running();
        let mut wanted = self.wanted_for(&running);
        wanted.references = REFERENCE_RELATIONS.to_vec();
        wanted.rust = anvil_lang_rust::Wanted::all();
        self.analyze_tree(&self.root, cache, inputs, &wanted)
    }

    /// Analyzes the project for `rules`: with type facts if one of them reads them.
    ///
    /// # Errors
    /// As [`Self::analyze`].
    pub fn analyze_for(
        &self,
        cache: &CacheMode,
        inputs: &Inputs,
        rules: &[&Rule],
    ) -> Result<Analysis, Error> {
        let wanted = self.wanted_for(rules);
        self.analyze_tree(&self.root, cache, inputs, &wanted)
    }

    /// What analyzing the project for `rules` computes. Type facts are for `rules` alone;
    /// what the rules that read one file at a time find in each is kept for every running
    /// rule, so a check of some rules doesn't check every file again, nor does the next
    /// check of all of them. Only the project's rules check its files: `rules` may be a
    /// query, whose answers aren't kept.
    fn wanted_for(&self, rules: &[&Rule]) -> Wanted<'_> {
        Wanted {
            types: reads(rules, types::RELATION),
            rust: anvil_lang_rust::Wanted::only(|relation| reads(rules, relation)),
            references: of_references(|relation| reads(rules, relation)),
            files: FileRules::of(&self.running()),
        }
    }

    /// The rules that aren't off.
    #[must_use]
    pub fn running(&self) -> Vec<&Rule> {
        self.rules
            .iter()
            .filter(|rule| rule.severity != Severity::Off)
            .collect()
    }

    /// Extracts `revision`'s tree into `home` (or finds it there) and analyzes it as the
    /// project is configured now, sharing the project's cache, so its unchanged files
    /// aren't parsed again. Its reads aren't the project's: a commit's tree never changes.
    ///
    /// # Errors
    /// If `revision` isn't a commit, its tree can't be extracted, or a manifest can't be
    /// read.
    pub fn analyze_base(
        &self,
        cache: &CacheMode,
        home: &Home,
        revision: &str,
    ) -> Result<(Base, Analysis), Error> {
        let started = Instant::now();
        let base = anvil_cache::checkout(home, &self.root, revision)?;
        let checkout = started.elapsed();
        // Type facts of the base are read as `base:` relations, and by every rule that runs
        // against the base alone.
        let running = self.running();
        let alone: Vec<&Rule> = running
            .iter()
            .copied()
            .filter(|rule| !rule.needs_base())
            .collect();
        let wants = |relation: &str| {
            reads(&running, &format!("{}{relation}", crate::store::BASE)) || reads(&alone, relation)
        };
        // A rule that reads one file at a time never reads the base: it checks its files.
        let wanted = Wanted {
            types: wants(types::RELATION),
            rust: anvil_lang_rust::Wanted::only(wants),
            references: of_references(wants),
            files: FileRules::of(&alone),
        };
        let mut analysis = self.analyze_tree(&base.root, cache, &Inputs::new(), &wanted)?;
        let stages = std::iter::once(("checkout".to_owned(), checkout)).chain(analysis.stages.0);
        analysis.stages = Stages(
            stages
                .map(|(stage, took)| (format!("base.{stage}"), took))
                .collect(),
        );
        Ok((base, analysis))
    }

    /// Analyzes the tree at `tree`: the project's own, or a base revision's.
    fn analyze_tree(
        &self,
        tree: &Path,
        cache: &CacheMode,
        inputs: &Inputs,
        wanted: &Wanted,
    ) -> Result<Analysis, Error> {
        let mut stages = Stages::default();
        let key =
            anvil_cache::extractor_key(anvil_lang_rust::EXTRACTOR.0, anvil_lang_rust::EXTRACTOR.1);
        let (files, project) = match cache {
            CacheMode::Home(home) => {
                let configured = self.config.project_id.as_deref();
                let id = stages.time("cache.project_id", || {
                    home.project_id(&self.root, configured)
                });
                let files = stages.time("cache.open", || FileCache::open(home, &id, tree, &key));
                (files, Some((home, id)))
            }
            CacheMode::Disabled => (FileCache::disabled(), None),
        };
        let languages = self.config.languages;
        let RustAnalysis {
            mut graph,
            mut facts,
            files: mut file_stats,
            method_calls,
            mut checked,
        } = if languages.rust {
            self.analyze_rust(tree, &files, inputs, wanted, &mut stages)?
        } else {
            RustAnalysis::none()
        };
        stages.time("cache.save", || files.save());
        let home = project.as_ref().map(|(home, id)| (*home, id));
        let place = Place {
            tree,
            home,
            files: &[],
        };
        for summarized in
            self.analyze_all_summarized(&place, inputs, wanted, &mut stages, &mut graph)?
        {
            add_files(&mut file_stats, summarized.files);
            checked.extend(summarized.checked);
        }
        stages.time("derive", || {
            let wanted = |relation: &str| wanted.references.contains(&relation);
            facts.extend(core_facts_of(&graph, &wanted).facts);
        });
        let mut db = None;
        if languages.typescript {
            let place = Place {
                tree,
                home,
                files: &wanted.files.typescript,
            };
            let ts = self.typescript(&place, inputs, &mut stages, &mut facts)?;
            add_files(&mut file_stats, ts.files);
            db = ts.db;
            checked.extend(ts.checked);
        }
        if wanted.types {
            let keep = project
                .as_ref()
                .map(|(home, project)| types::Keep { home, project });
            let started = Instant::now();
            self.type_facts(tree, keep, &method_calls, &mut facts, inputs)?;
            stages.push("types", started.elapsed());
        }
        Ok(Analysis {
            graph,
            facts,
            db,
            checked,
            files: file_stats,
            stages,
        })
    }

    /// The Rust tree at `tree`: its graph and facts, and what the rules that read one
    /// file at a time find in its files.
    fn analyze_rust(
        &self,
        tree: &Path,
        files: &FileCache,
        inputs: &Inputs,
        wanted: &Wanted,
        stages: &mut Stages,
    ) -> Result<RustAnalysis, Error> {
        let excluded = |path: &str| self.config.excludes(path);
        let rust = anvil_lang_rust::analyze(tree, files, &excluded, inputs, &wanted.rust)?;
        stages.push("rust.workspace", rust.stages.workspace);
        stages.push("rust.load", rust.stages.load);
        stages.push("rust.resolve", rust.stages.resolve);
        stages.push("rust.symbols", rust.stages.resolving.symbols);
        stages.push("rust.references", rust.stages.resolving.references);
        stages.push("rust.facts", rust.stages.resolving.facts);
        let checks = FileChecks::new(&self.library, &wanted.files.rust, Language::Rust);
        let started = Instant::now();
        let checked = syntax_files::check(&checks, &rust.sources, files, "rust-checked")?;
        stages.push("rust.files", started.elapsed());
        Ok(RustAnalysis {
            graph: rust.graph,
            facts: rust.facts,
            files: rust.files,
            method_calls: rust.method_calls,
            checked,
        })
    }

    /// The files of each summarized language the project has in the tree at `place`:
    /// as [`Self::analyze_summarized`] has them.
    fn analyze_all_summarized(
        &self,
        place: &Place<'_>,
        inputs: &Inputs,
        wanted: &Wanted,
        stages: &mut Stages,
        graph: &mut Graph,
    ) -> Result<Vec<Summarized>, Error> {
        let all = [
            self.analyze_summarized::<Swift>(place, inputs, wanted, stages, graph)?,
            self.analyze_summarized::<CSharp>(place, inputs, wanted, stages, graph)?,
            self.analyze_summarized::<Python>(place, inputs, wanted, stages, graph)?,
        ];
        Ok(all.into_iter().flatten().collect())
    }

    /// The files of `F` in the tree at `place`, if the project has it: their symbols and
    /// what their names resolve to, into `graph`, and what the rules that read one file
    /// at a time find in them.
    fn analyze_summarized<F: Summarizes>(
        &self,
        place: &Place<'_>,
        inputs: &Inputs,
        wanted: &Wanted,
        stages: &mut Stages,
        graph: &mut Graph,
    ) -> Result<Option<Summarized>, Error> {
        if !F::is_read(self.config.languages) {
            return Ok(None);
        }
        let files = match place.home {
            Some((home, id)) => {
                FileCache::open(home, id, place.tree, &anvil_lang::extractor_key::<F>())
            }
            None => FileCache::disabled(),
        };
        let excluded = |path: &str| self.config.excludes(path);
        let project = stages.time(format!("{}.load", F::NAME), || {
            anvil_lang::load::<F>(place.tree, &files, &excluded, inputs)
        });
        stages.time(format!("{}.resolve", F::NAME), || {
            project.resolve_into(graph);
        });
        let started = Instant::now();
        let language = F::LANGUAGE;
        let checks = FileChecks::new(&self.library, wanted.files.of_language(language), language);
        let kept_as = format!("{}-checked", F::PREFIX);
        let checked = syntax_files::check(&checks, &project.sources, &files, &kept_as)?;
        stages.push(format!("{}.files", F::NAME), started.elapsed());
        stages.time("cache.save", || files.save());
        let files = FileStats {
            by_stat: project.files.by_stat,
            by_content: project.files.by_content,
            computed: project.files.computed,
        };
        Ok(Some(Summarized { files, checked }))
    }

    /// Adds to `facts` the type facts of the Rust tree at `tree`: what its method calls
    /// call.
    fn type_facts(
        &self,
        tree: &Path,
        keep: Option<types::Keep<'_>>,
        method_calls: &[MethodCallSite],
        facts: &mut FactSet,
        inputs: &Inputs,
    ) -> Result<(), Error> {
        let target_dir = self.root.join("target");
        let tree = types::Tree {
            root: tree,
            target_dir: (tree != self.root).then_some(target_dir.as_path()),
            rust_analyzer: self.rust_analyzer.clone(),
        };
        let targets = types::method_targets(&tree, facts, method_calls, keep, inputs)?;
        types::insert(facts, targets);
        Ok(())
    }

    /// The TypeScript facts of the tree at `tree`: into its database with a cache (and
    /// the database), else into `facts`; and what the rules that read one file at a time
    /// found in its files.
    fn typescript(
        &self,
        place: &Place<'_>,
        inputs: &Inputs,
        stages: &mut Stages,
        facts: &mut FactSet,
    ) -> Result<TypeScript, Error> {
        let Place { tree, home, files } = *place;
        let checks = FileChecks::new(&self.library, files, Language::TypeScript);
        let excluded = |path: &str| self.config.excludes(path);
        let Some((home, id)) = home else {
            let extracted = stages.time("ts.extract", || {
                typescript::in_memory(tree, &excluded, &checks, inputs)
            })?;
            facts.extend(extracted.facts);
            return Ok(TypeScript {
                files: extracted.files,
                db: None,
                checked: extracted.checked,
            });
        };
        let path = home.project_cache(id).join(database_name(tree, &self.root));
        let db = stages.time("ts.open", || FactDb::open(&path))?;
        let synced = stages.time("ts.sync", || {
            typescript::sync(&db, tree, &excluded, &checks, inputs)
        })?;
        Ok(TypeScript {
            files: synced.files,
            db: Some(Arc::new(db)),
            checked: synced.checked,
        })
    }

    /// Runs the rules against an analysis, and against a base revision's if given: a
    /// violation the base has too is existing, one the baseline accepts is baselined.
    ///
    /// # Errors
    /// If a rule can't be evaluated.
    pub fn evaluate(
        &self,
        analysis: &Analysis,
        base: Option<(&Base, &Analysis)>,
    ) -> Result<Report, Error> {
        let mut timed = Timed {
            stages: analysis.stages.clone(),
            by_rule: Stages::default(),
        };
        let on = self
            .rules
            .iter()
            .filter(|rule| rule.severity != Severity::Off);
        let (running, skipped): (Vec<&Rule>, Vec<&Rule>) =
            on.partition(|rule| base.is_some() || !rule.needs_base());
        let facts = Facts {
            now: &analysis.facts,
            base: base.map(|(_, analysis)| &analysis.facts),
        };
        let databases = analysis.databases(base.map(|(_, analysis)| analysis));
        let mut violations = self.violations(facts, databases, &running, "", &mut timed)?;
        violations.extend(analysis.checked.violations(&running));
        timed
            .by_rule
            .0
            .extend(analysis.checked.took.iter().cloned());
        crate::evaluate::sort(&mut violations);
        let in_base = match base {
            Some((_, base_analysis)) => {
                timed.stages.extend(base_analysis.stages.clone());
                let comparable: Vec<&Rule> = running
                    .iter()
                    .copied()
                    .filter(|rule| !rule.needs_base())
                    .collect();
                let facts = Facts::of(&base_analysis.facts);
                let databases = base_analysis.databases(None);
                let mut found =
                    self.violations(facts, databases, &comparable, "base.", &mut timed)?;
                found.extend(base_analysis.checked.violations(&comparable));
                Some(found)
            }
            None => None,
        };
        let gone = classify(&mut violations, in_base.as_deref(), &self.baseline);
        let (symbols, facts) = analysis.counts()?;
        Ok(Report {
            violations,
            rules: running.iter().map(|rule| RuleInfo::of(rule)).collect(),
            skipped: skipped.iter().map(|rule| rule.name.clone()).collect(),
            base: base.map(|(base, _)| BaseInfo {
                revision: base.revision.clone(),
                commit: base.commit.clone(),
            }),
            gone,
            files: analysis.files,
            symbols,
            facts,
            stages: timed.stages,
            by_rule: timed.by_rule,
        })
    }

    /// The violations of those of `rules` that read the project over `facts`, timed as
    /// stages named after `prefix`. The rest checked each file as it was extracted.
    fn violations(
        &self,
        facts: Facts<'_>,
        databases: Databases,
        rules: &[&Rule],
        prefix: &str,
        timed: &mut Timed,
    ) -> Result<Vec<Violation>, Error> {
        let rules: Vec<&Rule> = rules
            .iter()
            .copied()
            .filter(|rule| rule.scope == Scope::Project)
            .collect();
        let rules = rules.as_slice();
        let started = Instant::now();
        let mut store = Store::new(facts, rules, databases);
        timed
            .stages
            .push(format!("{prefix}store"), started.elapsed());
        let started = Instant::now();
        store.evaluate_library(&self.library, rules)?;
        timed
            .stages
            .push(format!("{prefix}library"), started.elapsed());
        let started = Instant::now();
        let evaluated = evaluate(rules, &store)?;
        timed
            .stages
            .push(format!("{prefix}evaluate"), started.elapsed());
        for (rule, took) in evaluated.took {
            timed.by_rule.push(format!("{prefix}{rule}"), took);
        }
        // Nothing waits for the store to be freed.
        std::thread::spawn(move || drop(store));
        Ok(evaluated.violations)
    }

    /// The answers to `rule`, which reads one file at a time, in each of the project's
    /// TypeScript files: extracted now, and neither they nor the answers kept.
    ///
    /// # Errors
    /// If `rule` can't be evaluated.
    pub fn query_files(
        &self,
        rule: &Rule,
        cache: &CacheMode,
        inputs: &Inputs,
    ) -> Result<Vec<Vec<(String, crate::Binding)>>, Error> {
        let Scope::File(language) = rule.scope else {
            return Ok(Vec::new());
        };
        let checks = FileChecks::new(&self.library, &[rule], language);
        let excluded = |path: &str| self.config.excludes(path);
        let mut answers: Vec<_> = match language {
            Language::TypeScript if self.config.languages.typescript => {
                let checked = typescript::check_files(&self.root, &excluded, &checks, inputs)?;
                checked
                    .found
                    .into_iter()
                    .map(|(_, answer)| answer.bindings)
                    .collect()
            }
            Language::Rust if self.config.languages.rust => {
                let files = self.file_cache(cache);
                let sources = anvil_lang_rust::sources(&self.root, &files, &excluded, inputs)?;
                files.save();
                // Nothing is kept: a query's answers aren't the project's.
                let mut answers = Vec::new();
                for source in &sources {
                    let facts = anvil_lang_rust::syntax_facts(&source.name, &source.summary);
                    for found in checks.check(&facts)? {
                        answers.extend(found.into_iter().map(|answer| answer.bindings));
                    }
                }
                answers
            }
            Language::Swift => self.query_summarized::<Swift>(&checks, inputs)?,
            Language::CSharp => self.query_summarized::<CSharp>(&checks, inputs)?,
            Language::Python => self.query_summarized::<Python>(&checks, inputs)?,
            Language::TypeScript | Language::Rust => Vec::new(),
        };
        answers.sort();
        Ok(answers)
    }

    /// The answers to `checks` in each of `F`'s files: summarized now, nothing kept.
    fn query_summarized<F: Summarizes>(
        &self,
        checks: &FileChecks<'_>,
        inputs: &Inputs,
    ) -> Result<Vec<Vec<(String, crate::Binding)>>, Error> {
        if !F::is_read(self.config.languages) {
            return Ok(Vec::new());
        }
        let excluded = |path: &str| self.config.excludes(path);
        let files = FileCache::disabled();
        let project = anvil_lang::load::<F>(&self.root, &files, &excluded, inputs);
        let mut answers = Vec::new();
        for source in &project.sources {
            for found in checks.check(&source.facts())? {
                answers.extend(found.into_iter().map(|answer| answer.bindings));
            }
        }
        Ok(answers)
    }

    /// The cache of the project's Rust files, if `cache` keeps one.
    fn file_cache(&self, cache: &CacheMode) -> FileCache {
        let CacheMode::Home(home) = cache else {
            return FileCache::disabled();
        };
        let key = anvil_lang_rust::extractor_key();
        let id = home.project_id(&self.root, self.config.project_id.as_deref());
        FileCache::open(home, &id, &self.root, &key)
    }

    /// Every fact of the TypeScript file at `path` (relative to the root), its syntax too,
    /// as the project's rules see it: extracted now.
    ///
    /// # Errors
    /// If it can't be read.
    pub fn file_facts(&self, path: &str, inputs: &Inputs) -> Result<FactSet, Error> {
        let full = self.root.join(path);
        if Swift::reads(path) {
            return summarized_file_facts::<Swift>(path, &full, inputs);
        }
        if CSharp::reads(path) {
            return summarized_file_facts::<CSharp>(path, &full, inputs);
        }
        if Python::reads(path) {
            return summarized_file_facts::<Python>(path, &full, inputs);
        }
        let rust = Path::new(path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"));
        if rust {
            let text = inputs.read(&full).map_err(|source| Error::Read {
                path: full.clone(),
                source,
            })?;
            let summary = anvil_lang_rust::extract::summarize(&text);
            return Ok(anvil_lang_rust::syntax_facts(path, &summary));
        }
        let extraction = Extraction {
            syntax: Syntax::Wanted,
        };
        let text = inputs.read_to_string(&full).map_err(|source| Error::Read {
            path: full.clone(),
            source,
        })?;
        let imports = anvil_lang_ts::Imports::new(&self.root);
        Ok(anvil_lang_ts::extract(&imports, extraction, path, &text))
    }

    /// Analyzes the project and runs its rules.
    ///
    /// # Errors
    /// As [`Self::analyze`] and [`Self::evaluate`].
    pub fn check(&self, cache: &CacheMode, inputs: &Inputs) -> Result<Report, Error> {
        let analysis = self.analyze(cache, inputs)?;
        let report = self.evaluate(&analysis, None);
        // Nothing waits for the graph and its facts to be freed, one allocation at a time.
        std::thread::spawn(move || drop(analysis));
        report
    }
}

/// The database of the tree at `tree`: the project's own, or a base revision's (whose
/// tree is extracted under anvil's home, by commit).
fn database_name(tree: &Path, root: &Path) -> String {
    if tree == root {
        return "facts.db".to_owned();
    }
    let digest = anvil_cache::Digest::of_bytes(tree.as_os_str().as_encoded_bytes());
    format!("base-{}.db", digest.short(16))
}

/// What a check computes beyond each file's facts, because a rule reads it.
struct Wanted<'r> {
    /// Type facts, from rust-analyzer.
    types: bool,
    /// The Rust relations that are read.
    rust: anvil_lang_rust::Wanted,
    /// Those of the core relations made of references that are read: deriving all of them
    /// is most of deriving the core facts of a large graph.
    references: Vec<&'static str>,
    /// The rules that check each file, with its syntax.
    files: FileRules<'r>,
}

/// The rules that check each file of a language, with its syntax.
struct FileRules<'r> {
    typescript: Vec<&'r Rule>,
    rust: Vec<&'r Rule>,
    swift: Vec<&'r Rule>,
    csharp: Vec<&'r Rule>,
    python: Vec<&'r Rule>,
}

impl<'r> FileRules<'r> {
    fn of(rules: &[&'r Rule]) -> Self {
        Self {
            typescript: of_files(rules, Language::TypeScript),
            rust: of_files(rules, Language::Rust),
            swift: of_files(rules, Language::Swift),
            csharp: of_files(rules, Language::CSharp),
            python: of_files(rules, Language::Python),
        }
    }

    fn of_language(&self, language: Language) -> &[&'r Rule] {
        match language {
            Language::TypeScript => &self.typescript,
            Language::Rust => &self.rust,
            Language::Swift => &self.swift,
            Language::CSharp => &self.csharp,
            Language::Python => &self.python,
        }
    }
}

/// A tree's files of a summarized language: how they were found, and what their checks
/// found.
struct Summarized {
    files: FileStats,
    checked: Checked,
}

/// A tree's Rust: its graph and facts, how its files were found, its method calls (for
/// type facts), and what its files' checks found.
struct RustAnalysis {
    graph: Graph,
    facts: FactSet,
    files: FileStats,
    method_calls: Vec<MethodCallSite>,
    checked: Checked,
}

impl RustAnalysis {
    /// A tree with no Rust.
    fn none() -> Self {
        Self {
            graph: Graph::new(),
            facts: FactSet::new(),
            files: FileStats::default(),
            method_calls: Vec::new(),
            checked: Checked::default(),
        }
    }
}

/// Where a tree's TypeScript facts go: its fact database in `home`, if a cache is kept;
/// each file checked by `files`.
#[derive(Clone, Copy)]
struct Place<'a> {
    tree: &'a Path,
    home: Option<(&'a Home, &'a anvil_cache::ProjectId)>,
    files: &'a [&'a Rule],
}

/// A tree's TypeScript: how its files were looked at, its database if it has one, and
/// what its files' checks found.
struct TypeScript {
    files: FileStats,
    db: Option<Arc<FactDb>>,
    checked: Checked,
}

/// Every fact of `F`'s file at `path` (relative to the root; `full` from here), its
/// syntax too: summarized now.
fn summarized_file_facts<F: Frontend>(
    path: &str,
    full: &Path,
    inputs: &Inputs,
) -> Result<FactSet, Error> {
    let text = inputs.read_to_string(full).map_err(|source| Error::Read {
        path: full.to_path_buf(),
        source,
    })?;
    Ok(anvil_lang::file_facts::<F>(path, &text))
}

/// Adds to `total` how `more` files were looked at.
fn add_files(total: &mut FileStats, more: FileStats) {
    total.by_stat += more.by_stat;
    total.by_content += more.by_content;
    total.computed += more.computed;
}

fn reads(rules: &[&Rule], relation: &str) -> bool {
    rules
        .iter()
        .flat_map(|rule| &rule.relations)
        .any(|read| read == relation)
}

/// Those of [`REFERENCE_RELATIONS`] that are `read`.
fn of_references(read: impl Fn(&str) -> bool) -> Vec<&'static str> {
    REFERENCE_RELATIONS
        .iter()
        .copied()
        .filter(|&relation| read(relation))
        .collect()
}

/// Those of `rules` that read one `language` file at a time.
fn of_files<'r>(rules: &[&'r Rule], language: Language) -> Vec<&'r Rule> {
    rules
        .iter()
        .copied()
        .filter(|rule| rule.scope == Scope::File(language))
        .collect()
}
