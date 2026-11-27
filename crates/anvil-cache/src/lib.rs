//! anvil's home (`~/.anvil`) and its cache: per-file results kept by content, so every
//! worktree, branch and CI run of a project shares them (RFD0001, "The cache").
//!
//! - [`Home`]: where anvil keeps its files, and the only place anvil reads its environment.
//! - [`ProjectId`]: which project a checkout is.
//! - [`FileCache`]: per-file results by content, and a worktree's stat index.
//! - [`Inputs`]: what a check read of a project, and whether any of it changed.
//!
//! The mechanisms ([`CacheDir`], [`Digest`], [`Stat`], [`Observation`]) follow `oxc_cache`.
//! A cache never changes an answer by failing: anything unreadable is a miss, anything
//! unwritable is skipped.

mod base;
mod digest;
mod dir;
mod files;
mod home;
mod inputs;
mod project;
mod stat;
pub mod walk;

pub use base::{Base, BaseError, checkout};
pub use digest::Digest;
pub use dir::CacheDir;
pub use files::{FileCache, Found, Loaded, extractor_key};
pub use home::{Home, ServerMode, github_step_summary, rust_analyzer_from_env};
pub use inputs::{Inputs, Kind, Look};
pub use project::ProjectId;
pub use stat::{Observation, Stat, Timestamp};
