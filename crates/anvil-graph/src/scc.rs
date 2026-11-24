//! Cycles: the strongly connected components of each symbol's graph of children.

use rustc_hash::FxHashMap;

use crate::graph::SymbolIx;
use crate::lift::Dep;

/// Children of `parent` that all reach each other through its [`Dep`]s: a cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    pub parent: SymbolIx,
    /// Sorted; always more than one.
    pub members: Vec<SymbolIx>,
}

/// Every cycle in every parent's graph of children, ordered by parent and first member.
/// `deps` must be sorted, as [`crate::lift`] returns them.
#[must_use]
pub fn cycles(deps: &[Dep]) -> Vec<Cycle> {
    let mut cycles = Vec::new();
    for group in deps.chunk_by(|a, b| a.parent == b.parent) {
        let parent = group[0].parent;
        for members in components(group) {
            if members.len() > 1 {
                cycles.push(Cycle { parent, members });
            }
        }
    }
    cycles.sort_by(|a, b| (a.parent, &a.members).cmp(&(b.parent, &b.members)));
    cycles
}

/// Tarjan's strongly connected components of one parent's children, iteratively, so a
/// long chain doesn't overflow the stack. Each component is sorted.
fn components(deps: &[Dep]) -> Vec<Vec<SymbolIx>> {
    let mut nodes: Vec<SymbolIx> = deps.iter().flat_map(|dep| [dep.from, dep.to]).collect();
    nodes.sort_unstable();
    nodes.dedup();
    let index_of: FxHashMap<SymbolIx, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, &node)| (node, i))
        .collect();
    let mut edges = vec![Vec::new(); nodes.len()];
    for dep in deps {
        edges[index_of[&dep.from]].push(index_of[&dep.to]);
    }

    let mut state = Tarjan {
        index: vec![None; nodes.len()],
        low: vec![0; nodes.len()],
        on_stack: vec![false; nodes.len()],
        stack: Vec::new(),
        next: 0,
        components: Vec::new(),
    };
    for start in 0..nodes.len() {
        if state.index[start].is_none() {
            state.visit(start, &edges);
        }
    }
    state
        .components
        .into_iter()
        .map(|component| {
            let mut members: Vec<SymbolIx> = component.into_iter().map(|i| nodes[i]).collect();
            members.sort_unstable();
            members
        })
        .collect()
}

struct Tarjan {
    index: Vec<Option<usize>>,
    low: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    components: Vec<Vec<usize>>,
}

impl Tarjan {
    fn visit(&mut self, start: usize, edges: &[Vec<usize>]) {
        // (node, next edge to look at)
        let mut work = vec![(start, 0usize)];
        self.open(start);
        while let Some(&mut (node, ref mut edge)) = work.last_mut() {
            if let Some(&next) = edges[node].get(*edge) {
                *edge += 1;
                match self.index[next] {
                    None => {
                        self.open(next);
                        work.push((next, 0));
                    }
                    Some(index) if self.on_stack[next] => {
                        self.low[node] = self.low[node].min(index);
                    }
                    Some(_) => {}
                }
                continue;
            }
            work.pop();
            if let Some(&(caller, _)) = work.last() {
                self.low[caller] = self.low[caller].min(self.low[node]);
            }
            if Some(self.low[node]) == self.index[node] {
                self.close(node);
            }
        }
    }

    fn open(&mut self, node: usize) {
        self.index[node] = Some(self.next);
        self.low[node] = self.next;
        self.next += 1;
        self.stack.push(node);
        self.on_stack[node] = true;
    }

    fn close(&mut self, root: usize) {
        let mut component = Vec::new();
        while let Some(member) = self.stack.pop() {
            self.on_stack[member] = false;
            component.push(member);
            if member == root {
                break;
            }
        }
        self.components.push(component);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ix(i: u32) -> SymbolIx {
        // Tests build indexes directly: only their identity matters here.
        crate::graph::tests_support::ix(i)
    }

    fn dep(parent: u32, from: u32, to: u32) -> Dep {
        Dep {
            parent: ix(parent),
            from: ix(from),
            to: ix(to),
        }
    }

    #[test]
    fn a_chain_has_no_cycle() {
        assert_eq!(cycles(&[dep(0, 1, 2), dep(0, 2, 3)]), vec![]);
    }

    #[test]
    fn a_loop_is_one_cycle_with_every_member() {
        let found = cycles(&[dep(0, 1, 2), dep(0, 2, 3), dep(0, 3, 1), dep(0, 3, 4)]);
        assert_eq!(
            found,
            vec![Cycle {
                parent: ix(0),
                members: vec![ix(1), ix(2), ix(3)]
            }]
        );
    }

    #[test]
    fn cycles_are_per_parent() {
        // 1 -> 2 under parent 0, 2 -> 1 under parent 9: no single graph has both edges.
        assert_eq!(cycles(&[dep(0, 1, 2), dep(9, 2, 1)]), vec![]);
    }

    #[test]
    fn a_long_chain_back_to_its_start_does_not_overflow() {
        let n = 100_000;
        let mut deps: Vec<Dep> = (1..n).map(|i| dep(0, i, i + 1)).collect();
        deps.push(dep(0, n, 1));
        let found = cycles(&deps);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].members.len(), n as usize);
    }
}
