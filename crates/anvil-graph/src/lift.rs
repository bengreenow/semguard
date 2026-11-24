//! Lifting: every symbol is a graph of its children, and an edge anywhere below it is
//! an edge between the two children that contain its ends.

use rustc_hash::FxHashSet;

use crate::graph::{Graph, RefKind, SymbolIx};

/// Inside `parent`, the child `from` depends on the child `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Dep {
    pub parent: SymbolIx,
    pub from: SymbolIx,
    pub to: SymbolIx,
}

/// Every reference lifted to its ends' lowest common ancestor, deduplicated and sorted.
///
/// A reference lifts to nothing when its ends share no ancestor (two crates, or the
/// world outside the project) or when one end contains the other (a module importing
/// its own child's item never joins two siblings). `method` references are ignored:
/// they are resolved by name only.
#[must_use]
pub fn lift(graph: &Graph) -> Vec<Dep> {
    let depths = depths(graph);
    let mut deps = FxHashSet::default();
    for reference in graph.refs() {
        if reference.kind == RefKind::Method
            || graph.is_external(reference.from)
            || graph.is_external(reference.to)
        {
            continue;
        }
        if let Some(dep) = lift_one(graph, &depths, reference.from, reference.to) {
            deps.insert(dep);
        }
    }
    let mut deps: Vec<Dep> = deps.into_iter().collect();
    deps.sort_unstable();
    deps
}

/// Each symbol's depth: 0 for a root. Parents come before their children (`Graph`'s
/// invariant), so one pass in order suffices.
fn depths(graph: &Graph) -> Vec<u32> {
    let mut depths = vec![0u32; graph.len()];
    for (ix, symbol) in graph.symbols() {
        if let Some(parent) = symbol.parent {
            depths[ix.index()] = depths[parent.index()] + 1;
        }
    }
    depths
}

fn lift_one(graph: &Graph, depths: &[u32], from: SymbolIx, to: SymbolIx) -> Option<Dep> {
    let parent = |ix: SymbolIx| graph.symbol(ix).parent;
    let depth = |ix: SymbolIx| depths[ix.index()];
    let (mut a, mut b) = (from, to);
    let (mut child_a, mut child_b) = (None, None);
    while depth(a) > depth(b) {
        child_a = Some(a);
        a = parent(a)?;
    }
    while depth(b) > depth(a) {
        child_b = Some(b);
        b = parent(b)?;
    }
    while a != b {
        child_a = Some(a);
        child_b = Some(b);
        a = parent(a)?;
        b = parent(b)?;
    }
    Some(Dep {
        parent: a,
        from: child_a?,
        to: child_b?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Location, NewSymbol, Reference, SymbolKind};

    struct Tree {
        graph: Graph,
    }

    impl Tree {
        fn new(root: &str) -> Self {
            let mut graph = Graph::new();
            graph.add(NewSymbol {
                id: root.to_owned(),
                kind: SymbolKind::Crate,
                name: root.to_owned(),
                parent: None,
                location: None,
            });
            Self { graph }
        }

        fn add(&mut self, id: &str, kind: SymbolKind) -> SymbolIx {
            let (parent, name) = id.rsplit_once("::").unwrap();
            let parent = self.graph.get(parent).unwrap();
            self.graph.add(NewSymbol {
                id: id.to_owned(),
                kind,
                name: name.to_owned(),
                parent: Some(parent),
                location: None,
            })
        }

        fn refer(&mut self, from: &str, to: &str, kind: RefKind) {
            let reference = Reference {
                from: self.graph.get(from).unwrap(),
                to: self.graph.get(to).unwrap(),
                kind,
                site: Location {
                    file: "lib.rs".into(),
                    line: 1,
                },
            };
            self.graph.add_ref(reference);
        }

        fn deps(&self) -> Vec<(String, String, String)> {
            lift(&self.graph)
                .into_iter()
                .map(|dep| {
                    let id = |ix| self.graph.symbol(ix).id.to_string();
                    (id(dep.parent), id(dep.from), id(dep.to))
                })
                .collect()
        }
    }

    fn dep(parent: &str, from: &str, to: &str) -> (String, String, String) {
        (parent.to_owned(), from.to_owned(), to.to_owned())
    }

    #[test]
    fn an_edge_lifts_to_the_children_of_its_ends_common_ancestor() {
        let mut tree = Tree::new("app");
        tree.add("app::a", SymbolKind::Module);
        tree.add("app::a::x", SymbolKind::Module);
        tree.add("app::a::x::f", SymbolKind::Function);
        tree.add("app::b", SymbolKind::Module);
        tree.add("app::b::g", SymbolKind::Function);
        tree.refer("app::a::x::f", "app::b::g", RefKind::Call);
        assert_eq!(tree.deps(), vec![dep("app", "app::a", "app::b")]);
    }

    #[test]
    fn siblings_deep_in_the_tree_meet_at_their_parent() {
        let mut tree = Tree::new("app");
        tree.add("app::a", SymbolKind::Module);
        tree.add("app::a::f", SymbolKind::Function);
        tree.add("app::a::g", SymbolKind::Function);
        tree.refer("app::a::f", "app::a::g", RefKind::Call);
        assert_eq!(tree.deps(), vec![dep("app::a", "app::a::f", "app::a::g")]);
    }

    #[test]
    fn an_edge_into_ones_own_descendant_lifts_to_nothing() {
        let mut tree = Tree::new("app");
        tree.add("app::a", SymbolKind::Module);
        tree.add("app::a::f", SymbolKind::Function);
        tree.refer("app", "app::a::f", RefKind::Use);
        tree.refer("app::a::f", "app", RefKind::Value);
        assert_eq!(tree.deps(), vec![]);
    }

    #[test]
    fn method_references_and_externals_are_not_lifted() {
        let mut tree = Tree::new("app");
        tree.add("app::a", SymbolKind::Module);
        tree.add("app::b", SymbolKind::Module);
        tree.refer("app::a", "app::b", RefKind::Method);
        let var = tree.graph.external(&["std".to_owned(), "env".to_owned()]);
        let a = tree.graph.get("app::a").unwrap();
        tree.graph.add_ref(Reference {
            from: a,
            to: var,
            kind: RefKind::Call,
            site: Location {
                file: "lib.rs".into(),
                line: 1,
            },
        });
        assert_eq!(tree.deps(), vec![]);
    }
}
