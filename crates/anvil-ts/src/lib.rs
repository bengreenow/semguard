//! TypeScript and JavaScript for anvil (RFD0004): each file's facts from its text alone,
//! with oxc, so a changed file's facts are replaced without reading any other file.

mod bindings;
mod cx;
mod derive;
mod extract;
pub mod id;
mod identifiers;
mod ids;
mod lint;
mod out;
mod repeated;
mod resolve;
mod statements;
mod syntax;
mod types;
mod values;
mod walk;

pub use derive::{Dep, cycles, directories};
pub use extract::extract;
pub use lint::{
    CONFIG as LINT_CONFIG, Config as LintConfig, Lint, LintError, LintRule, OXC, lint_rule,
    rules as lint_rules,
};
pub use resolve::{Imports, Target};
pub use walk::{Walk, is_config, is_source, relative, walk};

/// The syntax facts (`syntax`): a file's expressions, bindings, functions, types and
/// statements. They're many, and mean nothing outside their file, so they're extracted
/// only for a rule that reads one, which checks one file at a time, and never kept
/// (RFD0005).
pub const SYNTAX: &[&str] = &[
    "ts:expr",
    "ts:operand",
    "ts:argument",
    "ts:names",
    "ts:property",
    "ts:spread",
    "ts:expr_type",
    "ts:comment_before",
    "ts:assigned",
    "ts:return",
    "ts:switch",
    "ts:binding",
    "ts:binding_type",
    "ts:binding_init",
    "ts:destructures",
    "ts:function",
    "ts:param",
    "ts:rest_param",
    "ts:this_param",
    "ts:returns",
    "ts:type",
    "ts:type_part",
    "ts:type_member",
    "ts:type_index",
    "ts:type_names",
    "ts:alias",
    "ts:type_param",
    "ts:type_bound",
    "ts:type_default",
    "ts:type_extends",
    "ts:expands",
    "ts:expanded",
    "ts:statement",
    "ts:next_statement",
    "ts:exported",
    "ts:multiline",
    "ts:documented",
    "ts:block_like",
    "ts:identifier",
    "ts:repeated",
];

/// Whether `relation` is one of the syntax facts.
#[must_use]
pub fn is_syntax(relation: &str) -> bool {
    SYNTAX.contains(&relation)
}

/// The core relations each file's extraction has of it: its declarations, references and
/// the edges they lift to. With every `ts:` relation, what a rule checked one file at a
/// time may read (RFD0005); the rest (cycles, fan-in, directories) are the project's.
const OF_A_FILE: &[&str] = &[
    "symbol",
    "parent",
    "within",
    "module_of",
    "defined_at",
    "ref",
    "dep",
];

/// Whether extracting a file finds `relation` of it: a rule that reads one file at a time
/// may read it.
#[must_use]
pub fn of_a_file(relation: &str) -> bool {
    relation.starts_with("ts:") || OF_A_FILE.contains(&relation)
}

/// Whether a file's syntax facts are extracted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Syntax {
    #[default]
    Unwanted,
    Wanted,
}

/// What's extracted of a file beyond its declarations, references, imports and exports.
#[derive(Clone, Copy, Default)]
pub struct Extraction<'l> {
    /// What oxlint finds in it (`ts:lint`), with this linter.
    pub lint: Option<&'l Lint>,
    pub syntax: Syntax,
}

impl Extraction<'_> {
    /// What files extracted so have but their syntax, as text: what a database's files
    /// were extracted with, so a change to it extracts them again. Syntax facts aren't
    /// kept, so whether they're extracted isn't part of it.
    #[must_use]
    pub fn key(&self) -> String {
        let (extractor, version) = EXTRACTOR;
        let lint = self.lint.map_or("", Lint::key);
        format!("{extractor}/{version};lint={lint}")
    }
}

/// The extractor's name and version: facts extracted by another version are extracted
/// again.
pub const EXTRACTOR: (&str, u32) = ("typescript", 3);

/// The TypeScript relations, with their arities.
pub const RELATIONS: &[(&str, usize)] = &[
    ("ts:import", 5),
    ("ts:export", 3),
    ("ts:reexport", 4),
    ("ts:resolved", 3),
    ("ts:unresolved", 2),
    ("ts:method_call", 4),
    ("ts:parse_error", 3),
    ("ts:lint", 3),
    // The syntax facts, extracted only when asked: see `SYNTAX`.
    ("ts:expr", 6),
    ("ts:operand", 3),
    ("ts:argument", 3),
    ("ts:names", 2),
    ("ts:property", 3),
    ("ts:spread", 2),
    ("ts:expr_type", 2),
    ("ts:comment_before", 2),
    ("ts:assigned", 2),
    ("ts:return", 2),
    ("ts:switch", 1),
    ("ts:binding", 6),
    ("ts:binding_type", 2),
    ("ts:binding_init", 2),
    ("ts:destructures", 2),
    ("ts:function", 5),
    ("ts:param", 3),
    ("ts:rest_param", 2),
    ("ts:this_param", 2),
    ("ts:returns", 2),
    ("ts:type", 5),
    ("ts:type_part", 3),
    ("ts:type_member", 4),
    ("ts:type_index", 3),
    ("ts:type_names", 2),
    ("ts:alias", 2),
    ("ts:type_param", 3),
    ("ts:type_bound", 2),
    ("ts:type_default", 2),
    ("ts:type_extends", 2),
    ("ts:expands", 2),
    ("ts:expanded", 1),
    ("ts:statement", 5),
    ("ts:next_statement", 3),
    ("ts:exported", 1),
    ("ts:multiline", 1),
    ("ts:documented", 1),
    ("ts:block_like", 1),
    ("ts:identifier", 4),
    ("ts:repeated", 2),
];
