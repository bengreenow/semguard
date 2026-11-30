//! The projects the server keeps: each one's last report and what it was computed from,
//! and a watcher that checks it again when something under it changes (RFD0002,
//! "Lifecycle").

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use anvil_cache::{Home, Inputs, Memories};
use anvil_check::CacheMode;
use notify::{RecursiveMode, Watcher as _};
use rustc_hash::FxHashMap;

use crate::log::log;
use crate::protocol::{Answer, Answered, ProjectStatus, Serialized};

/// How long after the last change seen a project is checked again: an editor saving, or
/// an agent writing a few files, is one change.
const SETTLE: Duration = Duration::from_millis(50);

/// Every project the server has been asked to check, by root.
pub struct Projects {
    home: Home,
    by_root: Mutex<FxHashMap<PathBuf, Arc<Project>>>,
}

struct Project {
    root: PathBuf,
    state: Mutex<State>,
    /// Signalled when a check of the project ends.
    done: Condvar,
    /// `None` if the root can't be watched; it's still checked, when asked.
    watcher: OnceLock<Option<notify::RecommendedWatcher>>,
    /// The rust-analyzer the last client to ask would run: the watcher's checks run it too.
    rust_analyzer: Mutex<Option<PathBuf>>,
    /// What its checks read and computed, kept for the next: one after an edit reads
    /// from disk only what changed (RFD0019).
    memory: Arc<Memories>,
}

#[derive(Default)]
struct State {
    /// Whether a check of the project is in progress; requests wait for it.
    checking: bool,
    kept: Option<Kept>,
    /// The project as the last check opened it, while what opening it read holds.
    opened: Option<Opened>,
    checks: u64,
    reused: u64,
}

/// Why a project has no report.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// The check failed, as it would have in a process of its own.
    #[error(transparent)]
    Check(#[from] anvil_check::Error),
    /// Its report couldn't be serialized.
    #[error("serializing the report: {0}")]
    Serialize(#[from] serde_json::Error),
}

/// A report, serialized, and what it was computed from.
struct Kept {
    report: Serialized,
    inputs: Inputs,
    at: Instant,
}

/// A project opened, and what opening it read: its configuration, its rules and their
/// library, and its baseline. Parsing its rules is most of opening it, and they change
/// far less often than what they check.
struct Opened {
    project: anvil_check::Project,
    inputs: Inputs,
}

impl Opened {
    fn open(root: &Path) -> Result<Self, anvil_check::Error> {
        let inputs = Inputs::new();
        let project = anvil_check::Project::open(root, &inputs)?;
        Ok(Self { project, inputs })
    }

    /// Whether nothing opening it read changed: opening it again would open it as it is.
    fn holds(&self) -> bool {
        self.inputs.changed().is_none()
    }
}

/// Who asked for a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    Client,
    /// The watcher, after a change.
    Watcher,
}

impl By {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Watcher => "watcher",
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Projects {
    pub fn new(home: Home) -> Self {
        Self {
            home,
            by_root: Mutex::default(),
        }
    }

    /// The report of the project at `root`, an absolute path: the one kept if nothing it
    /// was computed from changed, else a new one.
    ///
    /// # Errors
    /// As checking the project in a process of its own.
    pub fn check(
        &self,
        root: &Path,
        rust_analyzer: Option<PathBuf>,
    ) -> Result<Answered, CheckError> {
        let project = Arc::clone(
            locked(&self.by_root)
                .entry(root.to_path_buf())
                .or_insert_with(|| Arc::new(Project::new(root))),
        );
        *locked(&project.rust_analyzer) = rust_analyzer;
        let checked = project.check(&self.home, By::Client);
        Project::watch(&project, &self.home);
        checked
    }

    /// What the server keeps, by root.
    pub fn status(&self) -> Vec<ProjectStatus> {
        let projects: Vec<Arc<Project>> = locked(&self.by_root).values().cloned().collect();
        let mut status: Vec<ProjectStatus> = projects.iter().map(|p| p.status()).collect();
        status.sort_by(|a, b| a.root.cmp(&b.root));
        status
    }
}

/// Marks a project as being checked, until dropped: a check that panics still lets the
/// requests waiting for it go on.
struct Checking<'a>(&'a Project);

impl Drop for Checking<'_> {
    fn drop(&mut self) {
        locked(&self.0.state).checking = false;
        self.0.done.notify_all();
    }
}

impl Project {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            state: Mutex::default(),
            done: Condvar::new(),
            watcher: OnceLock::new(),
            rust_analyzer: Mutex::new(None),
            memory: Arc::default(),
        }
    }

    fn check(&self, home: &Home, by: By) -> Result<Answered, CheckError> {
        let started = Instant::now();
        let mut state = locked(&self.state);
        while state.checking {
            state = self
                .done
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        let waited = started.elapsed();
        // A check that reused the project opened didn't read its configuration, so the
        // report holds only if the project does too.
        if let Some(kept) = &state.kept
            && state.opened.as_ref().is_some_and(Opened::holds)
            && kept.inputs.changed().is_none()
        {
            let report = kept.report.clone();
            if by == By::Client {
                state.reused += 1;
            }
            drop(state);
            let took = started.elapsed();
            if by == By::Client {
                log(format_args!(
                    "check root={} answer=reused took_ms={} waited_ms={}",
                    self.root.display(),
                    took.as_millis(),
                    waited.as_millis()
                ));
            }
            return Ok(Answered {
                report,
                answer: Answer::Reused,
                waited,
                took,
            });
        }
        state.checking = true;
        // What the last check listed of the project, and the next one needn't list again.
        let inputs = state
            .kept
            .as_ref()
            .map_or_else(Inputs::new, |kept| Inputs::after(&kept.inputs));
        let mut opened = state.opened.take().filter(Opened::holds);
        drop(state);
        let checking = Checking(self);

        let result = self
            .run(&mut opened, home, &inputs)
            .map_err(CheckError::from)
            .and_then(|report| Ok(Serialized::of(&report)?));
        let took = started.elapsed();
        let mut state = locked(&self.state);
        state.checks += 1;
        state.opened = opened;
        state.kept = match &result {
            Ok(report) => Some(Kept {
                report: report.clone(),
                inputs,
                at: Instant::now(),
            }),
            Err(_) => None,
        };
        drop(state);
        drop(checking);
        log(format_args!(
            "check root={} answer=checked by={} took_ms={} waited_ms={} ok={}",
            self.root.display(),
            by.as_str(),
            took.as_millis(),
            waited.as_millis(),
            result.is_ok()
        ));
        Ok(Answered {
            report: result?,
            answer: Answer::Checked,
            waited,
            took,
        })
    }

    /// Checks the project as `opened` holds it, or as it opens now if it holds none, and
    /// leaves there the project it checked.
    fn run(
        &self,
        opened: &mut Option<Opened>,
        home: &Home,
        inputs: &Inputs,
    ) -> Result<anvil_check::Report, anvil_check::Error> {
        let project = match opened.take() {
            Some(project) => project,
            None => Opened::open(&self.root)?,
        };
        let project = &mut opened.insert(project).project;
        project
            .rust_analyzer
            .clone_from(&locked(&self.rust_analyzer));
        project.memory = Some(Arc::clone(&self.memory));
        project.check(&CacheMode::Home(home.clone()), inputs)
    }

    fn status(&self) -> ProjectStatus {
        let state = locked(&self.state);
        ProjectStatus {
            root: self.root.clone(),
            inputs: state.kept.as_ref().map(|kept| kept.inputs.len()),
            checked_ago: state.kept.as_ref().map(|kept| kept.at.elapsed()),
            checks: state.checks,
            reused: state.reused,
            watching: self.watcher.get().is_some_and(Option::is_some),
        }
    }

    /// Starts watching the project, if it isn't watched yet: a change under its root (but
    /// `target/` and `.git/`) checks it again once changes settle. The watcher only starts
    /// work early; a report is reused only once its inputs are looked at again.
    fn watch(project: &Arc<Self>, home: &Home) {
        project.watcher.get_or_init(|| {
            let watcher = watch(Arc::downgrade(project), home.clone());
            if let Err(err) = &watcher {
                log(format_args!(
                    "watch root={} error={err}",
                    project.root.display()
                ));
            }
            watcher.ok()
        });
    }
}

fn watch(project: Weak<Project>, home: Home) -> notify::Result<notify::RecommendedWatcher> {
    let root = project
        .upgrade()
        .map_or_else(PathBuf::new, |project| project.root.clone());
    // Events name paths resolved (`/private/var`, not `/var`).
    let resolved = std::fs::canonicalize(&root).unwrap_or(root);
    let ignored = [resolved.join("target"), resolved.join(".git")];
    let (sender, changes) = mpsc::channel::<()>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        // An error may have lost changes: check again.
        let relevant = event.map_or(true, |event| {
            event
                .paths
                .iter()
                .any(|path| !ignored.iter().any(|dir| path.starts_with(dir)))
        });
        if relevant {
            let _ = sender.send(());
        }
    })?;
    watcher.watch(&resolved, RecursiveMode::Recursive)?;
    std::thread::spawn(move || check_on_changes(&project, &home, &changes));
    Ok(watcher)
}

/// Checks the project each time changes settle, until it's gone.
fn check_on_changes(project: &Weak<Project>, home: &Home, changes: &mpsc::Receiver<()>) {
    while changes.recv().is_ok() {
        loop {
            match changes.recv_timeout(SETTLE) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let Some(project) = project.upgrade() else {
            return;
        };
        // A failed check is the client's to report, when it asks.
        let _ = project.check(home, By::Watcher);
    }
}
