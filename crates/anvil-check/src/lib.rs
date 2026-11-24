//! Checking a project: `anvil.toml` ([`config`]), rules in `.anvil/rules` ([`rules`]), and
//! their evaluation against the project's facts ([`evaluate`], [`project`]).

pub mod config;
pub mod evaluate;
pub mod project;
pub mod rules;
pub mod store;

pub use config::{Config, Severity};
pub use evaluate::{Binding, Site, Violation};
pub use project::{Analysis, CacheMode, Error, Project, Report, RuleInfo, Stages, find_root};
pub use rules::Rule;
