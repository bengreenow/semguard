//! A program's graph: its symbols, what contains what, what refers to what, and the
//! facts rules query about it (RFD0001).
//!
//! - [`Graph`]: symbols in a containment tree, and [`Reference`]s between them.
//! - [`lift`]: every symbol as a graph of its children ([`Dep`]).
//! - [`cycles`]: the strongly connected components of those graphs ([`Cycle`]).
//! - [`core_facts`]: the language-agnostic relations, as a [`FactSet`].
//! - [`words`]: the words of a comment or of code, for rules comparing the two, and
//!   [`comments`]: what a comment says and the code it leads.
//!
//! Frontends build the graph; everything after it is language-agnostic.

pub mod comments;
mod facts;
mod graph;
mod lift;
mod relation;
mod scc;
mod words;

pub use facts::{
    Atoms, CORE_RELATIONS, CoreFacts, FactSet, FactValue, REFERENCE_RELATIONS, core_facts,
    core_facts_of,
};
pub use graph::{Graph, Location, NewSymbol, RefKind, Reference, Symbol, SymbolIx, SymbolKind};
pub use lift::{Dep, lift};
pub use relation::Relation;
pub use scc::{Cycle, cycles};
pub use words::{code_words, words};
