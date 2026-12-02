//! The lock the running server holds, with its pid in it: at most one server per home.

use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};

use semguard_cache::Home;

/// A home's server lock, held for as long as the server runs. The OS releases it when the
/// process ends, however it ends.
#[derive(Debug)]
pub struct ServerLock {
    _file: File,
}

/// Who holds a home's [`ServerLock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    Free,
    /// A server, with its pid if it has written it yet.
    Held(Option<u32>),
}

impl ServerLock {
    /// Takes `home`'s lock and writes this process's pid in it, or `None` if another
    /// server holds it.
    ///
    /// # Errors
    /// If the lock file can't be opened or written.
    pub fn acquire(home: &Home) -> io::Result<Option<Self>> {
        std::fs::create_dir_all(home.root())?;
        // Not truncated when opened: a holder's pid stays until the lock is ours.
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(home.server_lock())?;
        if file.try_lock().is_err() {
            return Ok(None);
        }
        file.set_len(0)?;
        write!(file, "{}", std::process::id())?;
        file.flush()?;
        Ok(Some(Self { _file: file }))
    }

    /// Who holds `home`'s lock now.
    #[must_use]
    pub fn holder(home: &Home) -> Holder {
        let Ok(file) = File::open(home.server_lock()) else {
            return Holder::Free;
        };
        if file.try_lock_shared().is_ok() {
            return Holder::Free;
        }
        let pid = std::fs::read_to_string(home.server_lock())
            .ok()
            .and_then(|text| text.trim().parse().ok());
        Holder::Held(pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_holder_is_known_by_its_pid_and_a_second_taker_keeps_it() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("home"));
        assert_eq!(ServerLock::holder(&home), Holder::Free);
        let lock = ServerLock::acquire(&home).unwrap().unwrap();
        let held = Holder::Held(Some(std::process::id()));
        assert_eq!(ServerLock::holder(&home), held);
        assert!(ServerLock::acquire(&home).unwrap().is_none());
        assert_eq!(ServerLock::holder(&home), held);
        drop(lock);
        assert_eq!(ServerLock::holder(&home), Holder::Free);
    }
}
