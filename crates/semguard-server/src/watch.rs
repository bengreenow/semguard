//! Changes under a project's root, as the platform reports them (RFD0002, "Lifecycle"):
//! on macOS from `FSEvents`, which `semguard-fsevents` loads only once the server watches, and
//! elsewhere through notify.

use std::io;
use std::path::Path;

#[cfg(not(target_os = "macos"))]
use notify::{RecursiveMode, Watcher as _};
#[cfg(target_os = "macos")]
use semguard_fsevents::{Event, Watch};

/// What a watch saw.
#[derive(Debug, Clone, Copy)]
pub enum Change<'a> {
    /// Something at or under this path changed.
    At(&'a Path),
    /// Changes were lost: anything may have changed.
    Lost,
}

/// A watch of a root and everything under it, until dropped.
pub struct Watcher {
    #[cfg(target_os = "macos")]
    _watch: Watch,
    #[cfg(not(target_os = "macos"))]
    _watch: notify::RecommendedWatcher,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}

impl Watcher {
    /// Watches `root`, calling `changed` with each change, on a thread of the watch's
    /// own. Paths are named as the platform resolves them: `/private/var`, not `/var`.
    ///
    /// # Errors
    /// If the platform can't watch `root`.
    #[cfg(target_os = "macos")]
    pub fn new(root: &Path, changed: impl Fn(Change<'_>) + Send + 'static) -> io::Result<Self> {
        let watch = Watch::new(root, move |event| {
            changed(match event {
                Event::Changed(path) => Change::At(path),
                Event::Lost => Change::Lost,
            });
        })?;
        Ok(Self { _watch: watch })
    }

    /// Watches `root`, calling `changed` with each change, on a thread of the watch's
    /// own.
    ///
    /// # Errors
    /// If the platform can't watch `root`.
    #[cfg(not(target_os = "macos"))]
    pub fn new(root: &Path, changed: impl Fn(Change<'_>) + Send + 'static) -> io::Result<Self> {
        let mut watch =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
                Ok(event) => event
                    .paths
                    .iter()
                    .for_each(|path| changed(Change::At(path))),
                Err(_) => changed(Change::Lost),
            })
            .map_err(io::Error::other)?;
        watch
            .watch(root, RecursiveMode::Recursive)
            .map_err(io::Error::other)?;
        Ok(Self { _watch: watch })
    }
}
