//! A file summary: what one file declares, names, imports and says, from its text alone.
//! Cached by content, so a language bumps its [`crate::Frontend::VERSION`] whenever what
//! it extracts changes, and every language whenever this format does.

use serde::{Deserialize, Serialize};

/// A declaration's index in its file's [`FileSummary::decls`].
pub type DeclIx = u32;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSummary {
    /// Every declaration, in the order it's written: a parent before its members.
    pub decls: Vec<Decl>,
    /// Every name written that may be a declaration's: types, calls, bases.
    pub refs: Vec<NameRef>,
    /// `import Module` (Swift), `using` directives (C#), `import` and `from … import`
    /// (Python).
    pub imports: Vec<Import>,
    /// Calls of a method on a value, `x.save()`: known by name only.
    pub calls: Vec<MemberCall>,
    /// Every call, as its callee is written.
    pub callees: Vec<Callee>,
    /// Every labeled argument of a call (Swift's `sleep(nanoseconds:)`), and every named
    /// one (C#'s `Run(timeout: 5)`, `[Fact(Skip = "…")]`).
    pub arguments: Vec<Argument>,
    /// How code is written where a rule may care: `try!`, `async void`.
    pub sites: Vec<Site>,
    pub comments: Vec<Comment>,
    /// Where the file first fails to parse, if it does: what's around it is still read.
    pub error: Option<String>,
}

/// A declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decl {
    pub kind: DeclKind,
    /// Its name; for a Swift extension, the type it extends, as written (`Array`, `A.B`).
    pub name: String,
    /// The declaration it's written in, if any.
    pub parent: Option<DeclIx>,
    /// The C# namespace it's in (`App.Services`); `None` in C#'s global one, and in
    /// languages without namespaces.
    pub namespace: Option<String>,
    pub line: u32,
    /// How many lines it spans.
    pub lines: u32,
    /// Byte range `(start, end)` of the declaration's syntax node, or `(0, 0)` for synthetic
    /// declarations (such as a Go method's synthetic receiver extension).
    #[serde(default)]
    pub bytes: (u32, u32),
    /// Its modifiers as written: `public`, `static`, `async`, `override`.
    pub modifiers: Vec<String>,
    pub params: Vec<Param>,
    /// A function's return type as written, if it says.
    pub returns: Option<String>,
}

/// What a declaration is: each language's own word for it in [`DeclKind::as_str`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeclKind {
    Class,
    Struct,
    Enum,
    /// A Swift protocol.
    Protocol,
    /// A Swift extension: its members are the extended type's.
    Extension,
    Actor,
    Interface,
    Record,
    Delegate,
    /// A function outside any type.
    Function,
    /// A function of a type.
    Method,
    /// A Swift `init`, a C# constructor, a Python `__init__`.
    Constructor,
    Property,
    Field,
    /// A variable outside any type: Swift's `let` or `var`, a Python module's assignment.
    Variable,
    Event,
    /// An enum's case.
    Variant,
    /// A Swift `typealias`.
    TypeAlias,
    /// A module, namespace or package declared in a file: Ruby's `module`, Elixir's
    /// `defmodule`, OCaml's `module`. Its members are named through it.
    Module,
}

impl FileSummary {
    /// The summary of a file its parser gave up on: what it says, and nothing else.
    #[must_use]
    pub fn unparsed() -> Self {
        Self {
            error: Some("doesn't parse".to_owned()),
            ..Self::default()
        }
    }
}

impl DeclKind {
    /// The name rules see, as in `symbol(S, protocol, _)`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Protocol => "protocol",
            Self::Extension => "extension",
            Self::Actor => "actor",
            Self::Interface => "interface",
            Self::Record => "record",
            Self::Delegate => "delegate",
            Self::Function => "function",
            Self::Method => "method",
            Self::Constructor => "constructor",
            Self::Property => "property",
            Self::Field => "field",
            Self::Variable => "variable",
            Self::Event => "event",
            Self::Variant => "variant",
            Self::TypeAlias => "type",
            Self::Module => "module",
        }
    }

    /// Whether it holds members a path can name: `Type.member`.
    #[must_use]
    pub const fn is_type(self) -> bool {
        matches!(
            self,
            Self::Class
                | Self::Struct
                | Self::Enum
                | Self::Protocol
                | Self::Extension
                | Self::Actor
                | Self::Interface
                | Self::Record
                | Self::Module
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    /// As written; empty if it isn't.
    pub ty: String,
}

/// A name written in the file that may name a declaration: `User`, `Config.default`,
/// `helper(...)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameRef {
    /// The declaration it's written in; `None` for the file's top level.
    pub scope: Option<DeclIx>,
    /// Its segments: `["Greeter", "shared", "say"]`.
    pub path: Vec<String>,
    pub kind: NameUse,
    /// What it is if the project doesn't declare it.
    pub unknown: Unknown,
    pub line: u32,
}

/// What a name is if the project doesn't declare it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unknown {
    /// Something outside the project, by the path written: `Date`, `print`, as a name
    /// written as a type's is.
    Outside,
    /// A member of a value (`shared.save`), which the project's types may inherit: a call
    /// of it is of each method of its name.
    Member,
}

/// How a name is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NameUse {
    /// As a type.
    Type,
    /// Called, or constructed.
    Call,
    /// As a value: `Kind.a`.
    Value,
    /// Inherited, conformed to, implemented or extended.
    Inherit,
}

/// `import Foundation`; `using System.Text;`, `using static System.Math;`,
/// `using Json = System.Text.Json;`; `import os.path`, `from ..models import User as U`
/// (the path `models.User`, the level 2, the alias `U`), `from x import *`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Import {
    pub path: Vec<String>,
    /// The name it's bound to: C#'s `using X = ...;`, Python's `as X`, or the name a
    /// Python `from … import name` binds.
    pub alias: Option<String>,
    /// Its members are named without it: C#'s `using static`, Python's `import *`.
    pub is_static: bool,
    /// How many packages up a Python relative import starts (`from ..x`): 0 for none.
    pub level: u32,
    pub line: u32,
}

/// A method called on a value: `user.save()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberCall {
    pub scope: Option<DeclIx>,
    pub name: String,
    pub line: u32,
}

/// A call, by its callee as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Callee {
    pub scope: Option<DeclIx>,
    /// `print`, `Greeter.shared.say`, `self.save`, or `.save` on a value that isn't a name.
    pub callee: String,
    /// How many arguments it's given, a trailing closure with them.
    pub arguments: u32,
    pub line: u32,
}

/// A call's argument, by its label or name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Argument {
    pub scope: Option<DeclIx>,
    /// The call's callee as [`Callee`] has it; an attribute's name.
    pub callee: String,
    pub label: String,
    pub line: u32,
}

/// A construct of the language, as a language's `syntax` relation has it: what's
/// written, never a verdict on it (RFD0018). A `catch` with its parts, not an "empty
/// catch".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub scope: Option<DeclIx>,
    /// `catch`, `force_unwrap`, `package`: each language's list is in its module.
    pub kind: String,
    pub line: u32,
    pub parts: Vec<Part>,
    /// The innermost construct it's written in, by its index in [`FileSummary::sites`].
    pub outer: Option<u32>,
}

/// A part of a construct, as written: a `catch`'s `type`, `name` or `body`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// What it is of its construct: `type`, `name`, `body`.
    pub role: String,
    /// Its node's kind in the language's tree: `type_identifier`, `block`.
    pub node: String,
    /// Its text, with its runs of whitespace one space, if it's written on one line;
    /// empty if it spans lines (a body is known by its size).
    pub text: String,
    /// How many named nodes it holds, but comments: 0 for `{}` and `{ // why }`.
    pub children: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub kind: CommentKind,
    /// Its text without its markers (`//`, `///`, `/* */`, `#`, `"""`) and the space
    /// after them.
    pub text: String,
    pub line: u32,
    /// Where it's written among the file's code and its other comments.
    pub placement: Placement,
}

pub use anvil_graph::comments::{CommentKind, Placement};
