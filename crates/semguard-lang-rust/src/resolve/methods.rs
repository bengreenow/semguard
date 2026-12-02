//! What a method call may land on: resolved by name only, so an over-approximation kept
//! small by which crates can reach which, and by test code.

use rustc_hash::{FxHashMap, FxHashSet};
use semguard_graph::SymbolIx;

use super::Builder;

/// What a method call may land on: functions in impls and traits by name, the symbols
/// only compiled for tests, and the crates each crate can reach.
pub(super) struct Methods {
    pub(super) by_name: FxHashMap<String, Vec<SymbolIx>>,
    pub(super) test_only: FxHashSet<SymbolIx>,
    pub(super) reachable: Vec<FxHashSet<usize>>,
}

impl Methods {
    /// Whether code at `from` can call `to`: only if `from`'s crate can reach `to`'s, and,
    /// if `to` is test code, only from test code of its own crate: neither another crate
    /// nor a build without `cfg(test)` has it.
    pub(super) fn callable(&self, builder: &Builder<'_>, from: SymbolIx, to: SymbolIx) -> bool {
        let (from_crate, to_crate) = (builder.krate(from), builder.krate(to));
        self.reachable[from_crate].contains(&to_crate)
            && (!self.test_only.contains(&to)
                || (from_crate == to_crate && self.test_only.contains(&from)))
    }
}

/// More method candidates than this and a call is too ambiguous to be an edge.
pub(super) const MAX_METHOD_CANDIDATES: usize = 8;
