//! What a frontend kept of the files a check summarized, for the next check of the same
//! worktree in the same process (`semguard server`): a file edited again is summarized again
//! from it, as a tree-sitter frontend parses it again from its last tree, reusing what the
//! edit didn't touch. An agent edits the same few files turn after turn.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::frontend::{Frontend, Summarized};
use crate::summary::FileSummary;

/// At most this many files are kept, the most recently summarized...
const FILES: usize = 16;
/// ... and at most this many bytes of their text: a tree takes about thirty times its
/// text (a Go file's), so what's kept stays near 32 MiB.
const BYTES: usize = 1 << 20;

/// What a frontend kept of the files it summarized last, oldest first.
#[derive(Debug)]
pub struct Parses<P> {
    kept: Mutex<Vec<Kept<P>>>,
}

impl<P> Default for Parses<P> {
    fn default() -> Self {
        Self {
            kept: Mutex::default(),
        }
    }
}

/// What was kept of the file `name`, `bytes` long.
#[derive(Debug)]
struct Kept<P> {
    name: Arc<str>,
    parsed: Arc<P>,
    bytes: usize,
}

impl<P> Parses<P> {
    /// `F`'s summary of the file `name` with `text`: from what was kept of it, if
    /// anything, keeping what `F` keeps of it now (if reusable) and returning the parsed
    /// tree for Step 3.
    pub fn summarize<F: Frontend<Parsed = P>>(
        &self,
        name: &Arc<str>,
        text: &str,
    ) -> (FileSummary, Option<Arc<P>>) {
        let before = self.take(name).and_then(Arc::into_inner);
        let Summarized { summary, parsed } = F::summarize_again(text, before);
        let shared = parsed.map(Arc::new);
        if let Some(ref parsed) = shared
            && F::is_reusable(parsed)
        {
            self.keep(Kept {
                name: Arc::clone(name),
                parsed: Arc::clone(parsed),
                bytes: text.len(),
            });
        }
        (summary, shared)
    }

    /// What was kept of the file `name`, taken out: what it's summarized again from.
    fn take(&self, name: &str) -> Option<Arc<P>> {
        let mut kept = locked(&self.kept);
        let at = kept.iter().position(|kept| &*kept.name == name)?;
        Some(kept.remove(at).parsed)
    }

    /// Keeps `now`, unless it's larger than the bound, and drops what was kept least
    /// recently beyond the bounds: once the lock is let go, as dropping a tree takes time.
    fn keep(&self, now: Kept<P>) {
        if now.bytes > BYTES {
            return;
        }
        let gone: Vec<Kept<P>> = {
            let mut kept = locked(&self.kept);
            kept.push(now);
            let mut bytes: usize = kept.iter().map(|kept| kept.bytes).sum();
            let mut over = 0;
            while kept.len() - over > FILES || bytes > BYTES {
                bytes -= kept[over].bytes;
                over += 1;
            }
            kept.drain(..over).collect()
        };
        drop(gone);
    }

    /// How many files' are kept.
    #[cfg(test)]
    fn len(&self) -> usize {
        locked(&self.kept).len()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keeps `tree` as what was parsed of the file `name`, `bytes` long, in `store`.
    fn kept(store: &Parses<u32>, name: &str, tree: u32, bytes: usize) {
        store.keep(Kept {
            name: name.into(),
            parsed: Arc::new(tree),
            bytes,
        });
    }

    #[test]
    fn what_was_kept_of_a_file_is_taken_once() {
        let parses = Parses::default();
        kept(&parses, "a.go", 1, 10);
        kept(&parses, "b.go", 2, 10);
        assert_eq!(parses.take("a.go").as_deref(), Some(&1));
        assert_eq!(parses.take("a.go"), None);
        assert_eq!(parses.take("b.go").as_deref(), Some(&2));
        assert_eq!(parses.len(), 0);
    }

    #[test]
    fn the_files_kept_least_recently_are_dropped_beyond_the_bounds() {
        let parses = Parses::default();
        for file in 0..40 {
            kept(&parses, &format!("{file}.go"), file, 10);
        }
        assert_eq!(parses.len(), FILES);
        assert_eq!(parses.take("23.go"), None, "among the oldest");
        assert_eq!(parses.take("24.go").as_deref(), Some(&24));

        let parses = Parses::default();
        kept(&parses, "old.go", 1, BYTES / 2 + 1);
        kept(&parses, "new.go", 2, BYTES / 2 + 1);
        assert_eq!(parses.len(), 1);
        assert_eq!(parses.take("new.go").as_deref(), Some(&2));
        kept(&parses, "huge.go", 3, BYTES + 1);
        assert_eq!(parses.take("huge.go"), None, "larger than the bound");
    }
}
