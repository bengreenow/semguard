//! `semguard server`: one daemon per semguard home that keeps each project's last report and
//! what it was computed from, so a check of an unchanged project is a look at its files
//! (RFD0002).
//!
//! - [`client`]: finding the server, or starting it, and asking it.
//! - [`server`]: the server itself.
//! - [`protocol`]: what they say to each other, as JSON-RPC 2.0 ([`jsonrpc`]).
//! - [`lock`]: the lock the running server holds, one per home.

pub mod build;
#[cfg(unix)]
pub mod client;
#[cfg(unix)]
pub mod jsonrpc;
#[cfg(unix)]
pub mod lock;
#[cfg(unix)]
mod log;
#[cfg(unix)]
mod projects;
pub mod protocol;
#[cfg(unix)]
pub mod server;
#[cfg(not(unix))]
mod unsupported;
#[cfg(unix)]
mod watch;

pub use build::Build;
#[cfg(unix)]
pub use client::{CallError, CheckFailure, Client, Launcher};
pub use protocol::{
    About, Answer, CheckFailed, Checked, CheckedJson, Form, ProjectStatus, Reply, Status,
};
#[cfg(not(unix))]
pub use unsupported::{CallError, CheckFailure, Client, Launcher, server};
