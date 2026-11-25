//! What a client asks the server, and what it answers (RFD0002, "Protocol").

use std::path::PathBuf;
use std::time::Duration;

use anvil_check::Report;
use serde::{Deserialize, Serialize};

use crate::build::Build;

/// A JSON-RPC method and its params: `{"method": "check", "params": {"root": "…"}}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Call {
    /// Answers [`About`].
    About,
    /// Answers [`Checked`], or an error with [`CHECK_FAILED`] and [`CheckFailed`].
    Check(CheckParams),
    /// Answers [`Status`].
    Status,
    /// Answers `null`, then the server exits.
    Stop,
}

/// The project to check: its root, an absolute path; and the rust-analyzer its client
/// would run (`ANVIL_RUST_ANALYZER`, or one on its `PATH`), as the server's environment is
/// whichever client started it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckParams {
    pub root: PathBuf,
    #[serde(default)]
    pub rust_analyzer: Option<PathBuf>,
}

/// Which server answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub version: String,
    pub build: Build,
    pub pid: u32,
    /// How long it has run.
    pub up: Duration,
}

/// How the server came by a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// It had it, and nothing it was computed from had changed.
    Reused,
    /// It checked the project for this request.
    Checked,
}

impl Answer {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reused => "reused",
            Self::Checked => "checked",
        }
    }
}

/// A check's report, and how the server answered.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checked {
    pub report: Report,
    pub answer: Answer,
    /// How long the request waited for a check of the same project in progress.
    pub waited: Duration,
    /// How long the server took to answer, from the request to the report.
    pub took: Duration,
}

/// The error code of a check that failed as it would have without the server: a broken
/// rule, an unreadable manifest. The client reports it, and doesn't check again.
pub const CHECK_FAILED: i64 = 1;

/// Why a check failed: the error's message is the response's, and these its causes, in
/// order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckFailed {
    pub causes: Vec<String>,
}

/// What the server keeps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub about: About,
    pub projects: Vec<ProjectStatus>,
}

/// One project the server keeps, by root.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectStatus {
    pub root: PathBuf,
    /// How many files, paths and directories its report was computed from; `None` if it
    /// has no report.
    pub inputs: Option<usize>,
    /// How long ago its report was computed.
    pub checked_ago: Option<Duration>,
    /// How many times it was checked, and how many requests were answered by reusing a
    /// report.
    pub checks: u64,
    pub reused: u64,
    /// Whether changes under its root start a check before one is asked for.
    pub watching: bool,
}
