//! TypeScript and JavaScript for anvil (RFD0004): each file's facts from its text alone,
//! with oxc, so a changed file's facts are replaced without reading any other file.

mod derive;
mod extract;
pub mod id;
mod lint;
mod resolve;
mod walk;

pub use derive::{Dep, cycles, directories};
pub use extract::extract;
pub use lint::{
    CONFIG as LINT_CONFIG, Config as LintConfig, Lint, LintError, OXC, has_rule as has_lint_rule,
    rules as lint_rules,
};
pub use resolve::{Imports, Target};
pub use walk::{Walk, is_config, is_source, relative, walk};

/// The extractor's name and version: facts extracted by another version are extracted
/// again.
pub const EXTRACTOR: (&str, u32) = ("typescript", 1);

/// The TypeScript relations, with their arities.
pub const RELATIONS: &[(&str, usize)] = &[
    ("ts:import", 4),
    ("ts:export", 3),
    ("ts:reexport", 4),
    ("ts:resolved", 3),
    ("ts:unresolved", 2),
    ("ts:method_call", 4),
    ("ts:parse_error", 3),
    ("ts:lint", 3),
];
