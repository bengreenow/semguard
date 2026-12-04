//! Non-Unix fallback for `semguard-server`: the background daemon uses Unix domain sockets,
//! so on Windows checks fall back cleanly to running directly in-process.

use std::fmt;
use std::io;
use std::path::Path;

use semguard_cache::Home;
use semguard_check::Violation;

use crate::protocol::{About, Checked, Reply, Status};

#[derive(Debug, thiserror::Error)]
pub enum CallError {
    #[error("semguard server is not supported on this platform")]
    Unsupported,
}

#[derive(Debug)]
pub struct CheckFailure {
    message: String,
    cause: Option<Box<CheckFailure>>,
}

impl fmt::Display for CheckFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CheckFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause.as_deref().map(|e| e as _)
    }
}

#[derive(Debug)]
pub struct Client;

impl Client {
    pub fn connect(_home: &Home) -> Result<Self, CallError> {
        Err(CallError::Unsupported)
    }

    pub fn check<T: Reply>(&mut self, _root: &Path) -> Result<Result<T, CheckFailure>, CallError> {
        Err(CallError::Unsupported)
    }

    pub fn check_streaming(
        &mut self,
        root: &Path,
        _receive: &mut dyn FnMut(&[Violation]),
    ) -> Result<Result<Checked, CheckFailure>, CallError> {
        self.check(root)
    }

    pub fn about(&mut self) -> Result<About, CallError> {
        Err(CallError::Unsupported)
    }

    pub fn status(&mut self) -> Result<Status, CallError> {
        Err(CallError::Unsupported)
    }

    pub fn stop(&mut self) -> Result<(), CallError> {
        Err(CallError::Unsupported)
    }
}

#[derive(Debug)]
pub struct Launcher;

impl Launcher {
    #[must_use]
    pub fn new(_home: &Home) -> Self {
        Self
    }

    pub fn connect(&self) -> Result<Client, CallError> {
        Err(CallError::Unsupported)
    }
}

pub mod server {
    use std::io;
    use std::path::Path;

    use semguard_cache::Home;

    pub fn serve(_home: &Home, _on_ready: impl FnOnce(&Path)) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "semguard server is not supported on Windows; checks run directly in-process",
        ))
    }
}
