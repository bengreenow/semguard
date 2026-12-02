//! The facts no one file has: the directories files are in, and the cycles of the edges
//! files' references lift to. Both are derived from every file's facts after a change,
//! and are small next to them.

use std::collections::BTreeSet;

use rustc_hash::FxHashMap;
use semguard_graph::{FactSet, FactValue};

use crate::id::{self, ROOT};

/// The directories that hold `files`: each a symbol in its parent, and within its
/// ancestors.
pub fn directories<'a>(files: impl IntoIterator<Item = &'a str>) -> FactSet {
    let mut all = BTreeSet::new();
    for file in files {
        all.extend(id::directories(file));
    }
    let mut facts = FactSet::new();
    for directory in &all {
        let s = FactValue::from(*directory);
        let name = if *directory == ROOT {
            ROOT
        } else {
            id::base_name(directory)
        };
        facts.insert("symbol", vec![s.clone(), "directory".into(), name.into()]);
        facts.insert("within", vec![s.clone(), s.clone()]);
        if *directory != ROOT {
            facts.insert(
                "parent",
                vec![s.clone(), id::parent_directory(directory).into()],
            );
            for ancestor in id::directories(directory) {
                facts.insert("within", vec![s.clone(), ancestor.into()]);
            }
        }
    }
    facts
}

/// One lifted edge: in `parent`, the child `from` depends on the child `to`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dep {
    pub parent: String,
    pub from: String,
    pub to: String,
}

/// The cycles among `deps`: for each parent, each strongly connected component of more
/// than one child, as `scc(Parent, Scc, Size)` and `scc_member(Scc, Child)`. A
/// component is named after its parent and its first member, so its name doesn't change
/// when another cycle appears.
pub fn cycles(mut deps: Vec<Dep>) -> FactSet {
    deps.sort_unstable();
    deps.dedup();
    let mut facts = FactSet::new();
    for group in deps.chunk_by(|a, b| a.parent == b.parent) {
        for members in components(group) {
            let scc = format!("{}~{}", group[0].parent, members[0]);
            let scc = FactValue::from(scc.as_str());
            facts.insert(
                "scc",
                vec![
                    group[0].parent.as_str().into(),
                    scc.clone(),
                    members.len().into(),
                ],
            );
            for member in members {
                facts.insert("scc_member", vec![scc.clone(), member.into()]);
            }
        }
    }
    facts
}

/// The components of more than one node of one parent's edges, each sorted (Tarjan's).
fn components(edges: &[Dep]) -> Vec<Vec<&str>> {
    let mut index: FxHashMap<&str, usize> = FxHashMap::default();
    let mut names = Vec::new();
    for edge in edges {
        for node in [edge.from.as_str(), edge.to.as_str()] {
            index.entry(node).or_insert_with(|| {
                names.push(node);
                names.len() - 1
            });
        }
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    for edge in edges {
        out[index[edge.from.as_str()]].push(index[edge.to.as_str()]);
    }
    let mut tarjan = Tarjan {
        out: &out,
        order: vec![None; names.len()],
        low: vec![0; names.len()],
        on_stack: vec![false; names.len()],
        stack: Vec::new(),
        next: 0,
        found: Vec::new(),
    };
    for node in 0..names.len() {
        if tarjan.order[node].is_none() {
            tarjan.visit(node);
        }
    }
    let mut components: Vec<Vec<&str>> = tarjan
        .found
        .into_iter()
        .filter(|members| members.len() > 1)
        .map(|members| {
            let mut members: Vec<&str> = members.into_iter().map(|m| names[m]).collect();
            members.sort_unstable();
            members
        })
        .collect();
    components.sort();
    components
}

struct Tarjan<'g> {
    out: &'g [Vec<usize>],
    order: Vec<Option<usize>>,
    low: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    found: Vec<Vec<usize>>,
}

impl Tarjan<'_> {
    /// Visits `start` and what it reaches, without recursion: a deep chain of files
    /// mustn't overflow the stack.
    fn visit(&mut self, start: usize) {
        let mut work = vec![(start, 0usize)];
        self.enter(start);
        while let Some(&mut (node, ref mut next_edge)) = work.last_mut() {
            if let Some(&to) = self.out[node].get(*next_edge) {
                *next_edge += 1;
                match self.order[to] {
                    None => {
                        self.enter(to);
                        work.push((to, 0));
                    }
                    Some(order) if self.on_stack[to] => {
                        self.low[node] = self.low[node].min(order);
                    }
                    Some(_) => {}
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                self.low[parent] = self.low[parent].min(self.low[node]);
            }
            if Some(self.low[node]) == self.order[node] {
                let mut members = Vec::new();
                while let Some(member) = self.stack.pop() {
                    self.on_stack[member] = false;
                    members.push(member);
                    if member == node {
                        break;
                    }
                }
                self.found.push(members);
            }
        }
    }

    fn enter(&mut self, node: usize) {
        self.order[node] = Some(self.next);
        self.low[node] = self.next;
        self.next += 1;
        self.stack.push(node);
        self.on_stack[node] = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(parent: &str, from: &str, to: &str) -> Dep {
        Dep {
            parent: parent.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    fn strings(facts: &FactSet, relation: &str) -> Vec<String> {
        let mut rows: Vec<String> = facts
            .get(relation)
            .iter()
            .map(|row| {
                row.iter()
                    .map(|v| match v {
                        FactValue::Str(s) => s.to_string(),
                        FactValue::Int(n) => n.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        rows.sort();
        rows
    }

    #[test]
    fn directories_nest_up_to_the_root() {
        let facts = directories(["src/ui/a.ts", "src/b.ts"]);
        assert_eq!(
            strings(&facts, "symbol"),
            [". directory .", "src directory src", "src/ui directory ui"]
        );
        assert_eq!(strings(&facts, "parent"), ["src .", "src/ui src"]);
        assert!(strings(&facts, "within").contains(&"src/ui .".to_owned()));
    }

    #[test]
    fn a_cycle_is_a_component_of_more_than_one_child() {
        let facts = cycles(vec![
            dep("src", "src/a", "src/b"),
            dep("src", "src/b", "src/c"),
            dep("src", "src/c", "src/a"),
            dep("src", "src/c", "src/d"),
            dep(".", "src", "lib"),
        ]);
        assert_eq!(strings(&facts, "scc"), ["src src~src/a 3"]);
        assert_eq!(
            strings(&facts, "scc_member"),
            ["src~src/a src/a", "src~src/a src/b", "src~src/a src/c"]
        );
    }
}
