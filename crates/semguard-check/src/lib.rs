//! Checking a project: `semguard.toml` ([`config`]), rules in `.semguard/rules` ([`rules`]), and
//! their evaluation against the project's facts ([`evaluate`], [`project`]).

pub mod catalog;
pub mod compare;
pub mod config;
pub mod evaluate;
pub mod files;
pub mod grammars;
pub mod json;
pub mod packs;
pub mod project;
pub mod rules;
pub mod severity;
pub mod span;
pub mod store;
pub mod summarized;
pub mod syntax_files;
pub mod types;
pub mod typescript;

pub use compare::{Baseline, Gone, Identity};
pub use config::Config;
pub use evaluate::stream::OnViolations;
pub use evaluate::{Binding, Site, Status, Violation};
pub use project::{
    Analysis, CacheMode, Error, Project, Report, RuleInfo, Stages, find_root, project_root,
};
pub use rules::{IgnorePolicy, Rule};
pub use severity::Severity;
pub use span::{Position, SourceSpan};
