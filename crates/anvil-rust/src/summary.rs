//! A file summary: what one Rust file declares and names, extracted by `syn`.
//!
//! A summary depends only on the file's bytes, not on where the file sits in the module
//! tree, so it is cached by content (RFD0001, "Extracting Rust"). Bump [`VERSION`] whenever
//! what [`crate::extract::summarize`] produces changes.

use serde::{Deserialize, Serialize};

/// The summary format's version: part of the cache key.
pub const VERSION: u32 = 1;

/// What one file declares and names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSummary {
    /// Every item, in source order; an item's scope is always an earlier item or the file.
    pub items: Vec<Item>,
    pub uses: Vec<Use>,
    pub paths: Vec<PathRef>,
    pub method_calls: Vec<MethodCall>,
    /// Scopes with an `unsafe` block in them.
    pub unsafe_blocks: Vec<Scope>,
    /// Why the file couldn't be parsed, if it couldn't.
    pub error: Option<String>,
}

/// An item's index in its file's [`FileSummary::items`].
pub type ItemIx = u32;

/// The innermost item something is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    /// The file's own module, outside any item.
    File,
    Item(ItemIx),
}

/// A declared item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Its name; empty for an impl.
    pub name: String,
    pub kind: ItemKind,
    pub scope: Scope,
    pub visibility: Visibility,
    pub line: u32,
    /// Its attributes' paths (`test`, `cfg`, `tokio::test`).
    pub attributes: Vec<String>,
    /// What it derives, as written (`Debug`, `serde::Serialize`).
    pub derives: Vec<String>,
    /// Under `#[cfg(test)]` (this item; its ancestors are known when assembling).
    pub cfg_test: bool,
    /// An `unsafe fn`.
    pub is_unsafe: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// `mod name { ... }`: its items are in this file, scoped to it.
    InlineModule,
    /// `mod name;`: its items are in another file, found from `#[path]` or the name.
    FileModule {
        path: Option<String>,
    },
    Function,
    Struct,
    Enum,
    Variant,
    Union,
    Trait,
    /// A type alias, or a trait's or impl's associated type.
    Type,
    Const,
    Static,
    /// `macro_rules! name`.
    Macro,
    /// `impl Trait for SelfType`, or `impl SelfType`. `self_type` is `None` when the self
    /// type isn't a path (`impl Trait for (A, B)`).
    Impl {
        self_type: Option<RustPath>,
        trait_: Option<RustPath>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    Public,
    Crate,
    Super,
    In(String),
    Private,
}

impl Visibility {
    #[must_use]
    pub fn as_fact(&self) -> String {
        match self {
            Self::Public => "pub".to_owned(),
            Self::Crate => "pub(crate)".to_owned(),
            Self::Super => "pub(super)".to_owned(),
            Self::In(path) => format!("pub(in {path})"),
            Self::Private => "private".to_owned(),
        }
    }
}

/// A path as written, without generic arguments: `::std::env::var` or `crate::graph::Graph`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RustPath {
    /// Written with a leading `::`.
    pub global: bool,
    pub segments: Vec<String>,
}

impl RustPath {
    #[must_use]
    pub fn display(&self) -> String {
        let joined = self.segments.join("::");
        if self.global {
            format!("::{joined}")
        } else {
            joined
        }
    }
}

/// One name a `use` (or `extern crate`) brings into scope, or one glob.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Use {
    pub scope: Scope,
    pub path: RustPath,
    pub kind: UseKind,
    pub visibility: Visibility,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UseKind {
    /// Brings the path's target in as `alias` (its own name, unless renamed).
    Named { alias: String },
    /// Brings in everything the path's target holds.
    Glob,
}

/// A path written in code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathRef {
    pub scope: Scope,
    pub path: RustPath,
    pub kind: PathKind,
    pub line: u32,
}

/// Where a path is written, which says which namespace it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PathKind {
    Call,
    Type,
    Value,
    Macro,
    /// An impl's trait or self type.
    Impl,
}

/// `receiver.name(...)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MethodCall {
    pub scope: Scope,
    pub name: String,
    pub line: u32,
}
