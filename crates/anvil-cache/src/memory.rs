//! What a long-running process keeps in memory of a project's caches between its checks
//! (RFD0019): every result read from a [`crate::FileCache`] or put in one, so a check after
//! an edit reads from disk only what the edit changed. `anvil server` keeps one per
//! project; a check in its own process has none, and reads everything from disk.
//!
//! It holds what the disk holds, never anything else: a file's result is kept by the
//! digest of its content, so it's valid for as long as the key is; a worktree's own
//! results (`kept`) are checked by whoever reads them against what they were computed
//! from. Whatever a check of a cache didn't use, it drops when it saves.

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustc_hash::FxHashMap;

/// The memory of each of a project's caches, by the cache's name for its worktree and
/// extractor.
#[derive(Debug, Default)]
pub struct Memories {
    by_cache: Mutex<FxHashMap<String, Arc<Memory>>>,
}

impl Memories {
    /// The memory of the cache named `cache`.
    #[must_use]
    pub fn of(&self, cache: &str) -> Arc<Memory> {
        Arc::clone(locked(&self.by_cache).entry(cache.to_owned()).or_default())
    }

    /// How many results it keeps, over every cache.
    #[must_use]
    pub fn len(&self) -> usize {
        locked(&self.by_cache)
            .values()
            .map(|memory| memory.len())
            .sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// One cache's results, by where the cache keeps each on disk.
#[derive(Default)]
pub struct Memory {
    kept: Mutex<FxHashMap<String, Kept>>,
}

impl std::fmt::Debug for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memory")
            .field("results", &self.len())
            .finish()
    }
}

/// A result, and whether a check used it since the last one saved.
struct Kept {
    value: Arc<dyn Any + Send + Sync>,
    used: bool,
}

impl Memory {
    /// The result kept at `key`, if it's a `T`.
    #[must_use]
    pub fn get<T: Send + Sync + 'static>(&self, key: &str) -> Option<Arc<T>> {
        let mut kept = locked(&self.kept);
        let entry = kept.get_mut(key)?;
        let value = Arc::clone(&entry.value).downcast::<T>().ok()?;
        entry.used = true;
        Some(value)
    }

    /// Keeps `value` at `key`.
    pub fn put<T: Send + Sync + 'static>(&self, key: &str, value: Arc<T>) {
        locked(&self.kept).insert(key.to_owned(), Kept { value, used: true });
    }

    /// Drops what wasn't used since the last sweep, and starts the next.
    pub fn sweep(&self) {
        locked(&self.kept).retain(|_, kept| std::mem::take(&mut kept.used));
    }

    #[must_use]
    pub fn len(&self) -> usize {
        locked(&self.kept).len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_drops_what_no_check_used_since_the_last() {
        let memory = Memory::default();
        memory.put("a", Arc::new(1_u32));
        memory.put("b", Arc::new(2_u32));
        memory.sweep();
        assert_eq!(memory.get::<u32>("a").as_deref(), Some(&1));
        memory.sweep();
        assert_eq!(memory.get::<u32>("a").as_deref(), Some(&1));
        assert!(
            memory.get::<u32>("b").is_none(),
            "unused since the first sweep"
        );
        assert!(memory.get::<String>("a").is_none(), "kept as another type");
    }
}
