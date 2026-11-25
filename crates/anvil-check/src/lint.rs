//! oxlint's findings, `ts:lint(File, Line, Rule)`: found when a rule reads them, with the
//! oxlint rules the project's rules name on, besides those oxlint would run in it.

use datafox::{Atom, Clause, Program, Query, Term, Value};

/// The relation oxlint's findings are.
pub const RELATION: &str = "ts:lint";

/// The oxlint rules `program` and `queries` name: the third argument of each `ts:lint`
/// atom (or `base:ts:lint`), when it's a string.
pub(crate) fn named_in(program: &Program, queries: &[Query]) -> Vec<String> {
    let bodies = program
        .rules
        .iter()
        .flat_map(|rule| rule.body.iter().cloned());
    let asked = program
        .queries
        .iter()
        .chain(queries)
        .flat_map(Query::clauses);
    bodies
        .chain(asked)
        .filter_map(|clause| match clause {
            Clause::Atom(atom) | Clause::Negated(atom) => named_by(&atom),
            Clause::Builtin { .. } => None,
        })
        .collect()
}

fn named_by(atom: &Atom) -> Option<String> {
    let lint = atom.predicate == RELATION
        || atom.predicate.strip_prefix(crate::store::BASE) == Some(RELATION);
    match atom.args.get(2) {
        Some(Term::Const(Value::String(rule))) if lint => Some(rule.to_string()),
        _ => None,
    }
}
