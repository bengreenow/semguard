//! `anvil server`: one daemon per anvil home that keeps each project's last report and
//! what it was computed from, so a check of an unchanged project is a look at its files
//! (RFD0002).
//!
//! - [`client`]: finding the server, or starting it, and asking it.
//! - [`server`]: the server itself.
//! - [`protocol`]: what they say to each other, as JSON-RPC 2.0 ([`jsonrpc`]).
//! - [`lock`]: the lock the running server holds, one per home.

pub mod build;
pub mod client;
pub mod jsonrpc;
pub mod lock;
mod log;
mod projects;
pub mod protocol;
pub mod server;
mod watch;

pub use build::Build;
pub use client::{CallError, CheckFailure, Client, Launcher};
pub use protocol::{
    About, Answer, CheckFailed, Checked, CheckedJson, Form, ProjectStatus, Reply, Status,
};
