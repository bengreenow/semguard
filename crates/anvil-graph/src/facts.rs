//! Facts: the relations rules query, as tuples of strings and integers.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::graph::{Graph, SymbolIx};
use crate::lift::{Dep, lift};
use crate::relation::Relation;
use crate::scc::{Cycle, cycles};

/// One value of a fact.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FactValue {
    Str(Arc<str>),
    Int(i64),
}

impl From<&str> for FactValue {
    fn from(value: &str) -> Self {
        Self::Str(value.into())
    }
}

impl From<Arc<str>> for FactValue {
    fn from(value: Arc<str>) -> Self {
        Self::Str(value)
    }
}

impl From<i64> for FactValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<u32> for FactValue {
    fn from(value: u32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<usize> for FactValue {
    fn from(value: usize) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

/// Strings that recur in many facts (a kind, a name), each allocated once.
#[derive(Debug, Default)]
pub struct Atoms<'a>(FxHashMap<&'a str, Arc<str>>);

impl<'a> Atoms<'a> {
    pub fn get(&mut self, text: &'a str) -> FactValue {
        FactValue::Str(Arc::clone(
            self.0.entry(text).or_insert_with(|| Arc::from(text)),
        ))
    }
}

/// Facts by relation name. A relation's tuples all have the same arity.
#[derive(Debug, Clone, Default)]
pub struct FactSet {
    relations: BTreeMap<&'static str, Vec<Vec<FactValue>>>,
}

impl FactSet {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, relation: &'static str, tuple: Vec<FactValue>) {
        self.relations.entry(relation).or_default().push(tuple);
    }

    /// Adds `tuples` to `relation`, at once.
    pub fn extend_relation(&mut self, relation: &'static str, tuples: Vec<Vec<FactValue>>) {
        let existing = self.relations.entry(relation).or_default();
        if existing.is_empty() {
            *existing = tuples;
        } else {
            existing.extend(tuples);
        }
    }

    /// Adds every fact of `other`.
    /// Makes each relation a set: sorted, each tuple once.
    pub fn dedup(&mut self) {
        for tuples in self.relations.values_mut() {
            tuples.sort_unstable();
            tuples.dedup();
        }
    }

    pub fn extend(&mut self, other: Self) {
        for (relation, tuples) in other.relations {
            self.relations.entry(relation).or_default().extend(tuples);
        }
    }

    pub fn relations(&self) -> impl Iterator<Item = (&'static str, &[Vec<FactValue>])> {
        self.relations
            .iter()
            .map(|(name, tuples)| (*name, tuples.as_slice()))
    }

    #[must_use]
    pub fn get(&self, relation: &str) -> &[Vec<FactValue>] {
        self.relations.get(relation).map_or(&[], Vec::as_slice)
    }

    /// How many facts there are, in every relation.
    #[must_use]
    pub fn len(&self) -> usize {
        self.relations.values().map(Vec::len).sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Keeps only the relations `keep` says to.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.relations.retain(|relation, _| keep(relation));
    }

    /// Consumes the set, relation by relation.
    pub fn into_relations(self) -> impl Iterator<Item = (&'static str, Vec<Vec<FactValue>>)> {
        self.relations.into_iter()
    }
}

/// The core relations: what [`core_facts`] produces, in every language.
pub const CORE_RELATIONS: &[Relation] = &[
    Relation::new(
        "symbol",
        &["S", "Kind", "Name"],
        "`S` is a symbol named `Name`. Kinds: `crate`, `module`, `function`, `struct`, `enum`, \
         `variant`, `union`, `trait`, `impl`, `type`, `const`, `static`, `macro`, `external` \
         (outside the project, by its path as written), and each frontend's own. TypeScript: \
         `directory`, `module` (a file), `class`, `interface`, `enum`, `namespace`, \
         `variable`, `export`, `value`. Swift and C#: `module` (a Swift module), \
         `project` (a C# project), `file`, `namespace`, `class`, `struct`, `enum`, \
         `protocol`, `extension`, `actor`, `interface`, `record`, `delegate`, `method`, \
         `constructor`, `property`, `field`, `variable`, `event`. Python: `package` (a source \
         root), `module` (a file), `class`, `function`, `method`, `constructor`, `field`, \
         `variable`, `type`.",
    ),
    Relation::new(
        "parent",
        &["S", "Parent"],
        "`S` is written directly in `Parent`: an item in its module, a module in its \
         crate or directory, a method in its type.",
    ),
    Relation::new(
        "within",
        &["S", "Ancestor"],
        "`S` is `Ancestor` or written anywhere in it: `within(From, \"app::config\")`.",
    ),
    Relation::new(
        "module_of",
        &["S", "M"],
        "`M` is the innermost module (or file, directory, namespace) strictly containing `S`.",
    ),
    Relation::new(
        "defined_at",
        &["S", "File", "Line"],
        "Where `S` is defined: a file relative to the project root, and a 1-based line.",
    ),
    Relation::new(
        "ref",
        &["From", "To", "Kind", "File", "Line"],
        "A name written in `From` resolves to `To`, at `File:Line`. Kinds: `use`, `call`, \
         `type`, `value`, `macro`, `impl`, `method` (a method called on a value, resolved \
         by its name).",
    ),
    Relation::new("fan_in", &["S", "N"], "`N` distinct symbols refer to `S`."),
    Relation::new(
        "dep",
        &["Parent", "From", "To"],
        "Children `From` and `To` of `Parent` are joined by a lifted edge: something in \
         `From` refers to something in `To`.",
    ),
    Relation::new(
        "scc",
        &["Parent", "Scc", "Size"],
        "A cycle: a strongly connected component of `Parent`'s `dep` graph, of `Size` (more \
         than one) children.",
    ),
    Relation::new("scc_member", &["Scc", "S"], "`S` is in the cycle `Scc`."),
];

/// The language-agnostic relations of `graph` (RFD0001, "The core relations"), with
/// what they were computed from.
#[derive(Debug)]
pub struct CoreFacts {
    pub facts: FactSet,
    pub deps: Vec<Dep>,
    pub cycles: Vec<Cycle>,
}

/// The core relations derived only when they're read: a row per symbol and ancestor, per
/// symbol in a module, or per reference. On a large graph they're most of the time
/// [`core_facts`] takes (zed's 1.6 million references, Django's 255,000 ancestors), so
/// [`core_facts_of`] skips those no rule reads.
pub const ON_DEMAND_RELATIONS: &[&str] = &[
    "within",
    "module_of",
    "ref",
    "fan_in",
    "dep",
    "scc",
    "scc_member",
];

/// Computes the core relations of `graph`.
#[must_use]
pub fn core_facts(graph: &Graph) -> CoreFacts {
    core_facts_of(graph, &|_| true)
}

/// Computes the core relations of `graph`, but of [`ON_DEMAND_RELATIONS`] only those
/// `wanted`.
#[must_use]
pub fn core_facts_of(graph: &Graph, wanted: &dyn Fn(&str) -> bool) -> CoreFacts {
    let ids: Vec<Arc<str>> = graph
        .symbols()
        .map(|(_, symbol)| Arc::clone(&symbol.id))
        .collect();
    let id = |ix: SymbolIx| FactValue::Str(Arc::clone(&ids[ix.index()]));
    let mut atoms = Atoms::default();
    let mut facts = FactSet::new();

    let mut symbols = Vec::with_capacity(graph.len());
    let mut parents = Vec::with_capacity(graph.len());
    let mut defined_at = Vec::with_capacity(graph.len());
    for (ix, symbol) in graph.symbols() {
        symbols.push(vec![
            id(ix),
            atoms.get(symbol.kind.as_str()),
            atoms.get(&symbol.name),
        ]);
        if let Some(parent) = symbol.parent {
            parents.push(vec![id(ix), id(parent)]);
        }
        if let Some(location) = &symbol.location {
            defined_at.push(vec![
                id(ix),
                Arc::clone(&location.file).into(),
                location.line.into(),
            ]);
        }
    }
    facts.extend_relation("symbol", symbols);
    facts.extend_relation("parent", parents);
    facts.extend_relation("defined_at", defined_at);
    if wanted("within") {
        let within = graph
            .symbols()
            .flat_map(|(ix, _)| graph.ancestors(ix).map(move |ancestor| (ix, ancestor)))
            .map(|(ix, ancestor)| vec![id(ix), id(ancestor)])
            .collect();
        facts.extend_relation("within", within);
    }
    if wanted("module_of") {
        let module_of = graph
            .symbols()
            .filter(|&(ix, _)| !graph.is_external(ix))
            .filter_map(|(ix, _)| Some(vec![id(ix), id(graph.module_of(ix)?)]))
            .collect();
        facts.extend_relation("module_of", module_of);
    }

    if wanted("ref") || wanted("fan_in") {
        reference_facts(graph, &id, &mut atoms, &mut facts, wanted);
    }
    let mut core = CoreFacts {
        facts,
        deps: Vec::new(),
        cycles: Vec::new(),
    };
    if wanted("dep") || wanted("scc") || wanted("scc_member") {
        dependency_facts(graph, &id, &mut core);
    }
    core
}

/// `ref` and `fan_in`, of those `wanted`.
fn reference_facts(
    graph: &Graph,
    id: &dyn Fn(SymbolIx) -> FactValue,
    atoms: &mut Atoms<'_>,
    facts: &mut FactSet,
    wanted: &dyn Fn(&str) -> bool,
) {
    if wanted("ref") {
        let refs = graph
            .refs()
            .iter()
            .map(|reference| {
                vec![
                    id(reference.from),
                    id(reference.to),
                    atoms.get(reference.kind.as_str()),
                    Arc::clone(&reference.site.file).into(),
                    reference.site.line.into(),
                ]
            })
            .collect();
        facts.extend_relation("ref", refs);
    }
    if !wanted("fan_in") {
        return;
    }
    let mut referrers: FxHashMap<SymbolIx, FxHashSet<SymbolIx>> = FxHashMap::default();
    for reference in graph.refs() {
        if reference.from != reference.to {
            referrers
                .entry(reference.to)
                .or_default()
                .insert(reference.from);
        }
    }
    let mut fan_in: Vec<(SymbolIx, usize)> = referrers
        .into_iter()
        .map(|(to, from)| (to, from.len()))
        .collect();
    fan_in.sort_unstable();
    for (to, count) in fan_in {
        facts.insert("fan_in", vec![id(to), count.into()]);
    }
}

/// `dep`, `scc` and `scc_member` into `core`, with what they were computed from.
fn dependency_facts(graph: &Graph, id: &dyn Fn(SymbolIx) -> FactValue, core: &mut CoreFacts) {
    let deps = lift(graph);
    for dep in &deps {
        core.facts
            .insert("dep", vec![id(dep.parent), id(dep.from), id(dep.to)]);
    }
    let cycles = cycles(&deps);
    for (scc, cycle) in cycles.iter().enumerate() {
        core.facts.insert(
            "scc",
            vec![id(cycle.parent), scc.into(), cycle.members.len().into()],
        );
        for &member in &cycle.members {
            core.facts
                .insert("scc_member", vec![scc.into(), id(member)]);
        }
    }
    core.deps = deps;
    core.cycles = cycles;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Location, NewSymbol, RefKind, Reference, SymbolKind};

    fn add(graph: &mut Graph, id: &str, kind: SymbolKind) -> SymbolIx {
        let (parent, name) = id
            .rsplit_once("::")
            .map_or((None, id), |(parent, name)| (graph.get(parent), name));
        graph.add(NewSymbol {
            id: id.into(),
            kind,
            name: name.to_owned(),
            parent,
            location: Some(Location {
                file: "src/lib.rs".into(),
                line: 1,
            }),
        })
    }

    fn call(graph: &mut Graph, from: SymbolIx, to: SymbolIx) {
        graph.add_ref(Reference {
            from,
            to,
            kind: RefKind::Call,
            site: Location {
                file: "src/lib.rs".into(),
                line: 2,
            },
        });
    }

    fn strings(tuples: &[Vec<FactValue>]) -> Vec<String> {
        tuples
            .iter()
            .map(|tuple| {
                tuple
                    .iter()
                    .map(|value| match value {
                        FactValue::Str(s) => s.to_string(),
                        FactValue::Int(i) => i.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn two_modules_calling_each_other_are_one_cycle() {
        let mut graph = Graph::new();
        add(&mut graph, "app", SymbolKind::Crate);
        add(&mut graph, "app::a", SymbolKind::Module);
        let f = add(&mut graph, "app::a::f", SymbolKind::Function);
        add(&mut graph, "app::b", SymbolKind::Module);
        let g = add(&mut graph, "app::b::g", SymbolKind::Function);
        call(&mut graph, f, g);
        call(&mut graph, g, f);

        let core = core_facts(&graph);
        assert_eq!(
            strings(core.facts.get("dep")),
            ["app app::a app::b", "app app::b app::a"]
        );
        assert_eq!(strings(core.facts.get("scc")), ["app 0 2"]);
        assert_eq!(
            strings(core.facts.get("scc_member")),
            ["0 app::a", "0 app::b"]
        );
        assert_eq!(
            strings(core.facts.get("fan_in")),
            ["app::a::f 1", "app::b::g 1"]
        );
    }

    #[test]
    fn within_is_reflexive_and_transitive() {
        let mut graph = Graph::new();
        add(&mut graph, "app", SymbolKind::Crate);
        add(&mut graph, "app::a", SymbolKind::Module);
        add(&mut graph, "app::a::f", SymbolKind::Function);
        let core = core_facts(&graph);
        let within = strings(core.facts.get("within"));
        assert!(within.contains(&"app::a::f app::a::f".to_owned()));
        assert!(within.contains(&"app::a::f app::a".to_owned()));
        assert!(within.contains(&"app::a::f app".to_owned()));
        assert_eq!(within.len(), 6);
        assert_eq!(
            strings(core.facts.get("module_of")),
            ["app::a app", "app::a::f app::a"]
        );
    }
}
