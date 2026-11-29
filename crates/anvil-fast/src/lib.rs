//! Spike: anvil's rules compiled for one file's facts.
//!
//! A rule's body is planned once into steps over numbered slots, so evaluating it binds
//! values in an array, never in a map of names. Values are interned: a string is a `u32`,
//! and a regex is matched once per string it's asked about. What a body derives goes
//! into a relation stored flat, with indexes built when a lookup first needs them.
//! Recursive strata are evaluated to a fixpoint, naively.

use std::cell::RefCell;
use std::rc::Rc;

type Index = FxHashMap<u64, Vec<u32>>;
use std::sync::Arc;

use anvil_graph::{FactSet, FactValue};
use datafox::{Aggregate, Atom, Clause, Head, HeadTerm, Program, Query, Term, Value};
use regex::Regex;
use rustc_hash::{FxHashMap, FxHashSet};

/// A value: an integer, or an interned string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Val {
    Int(i64),
    Sym(u32),
}

/// Every string a check has seen, by its number.
#[derive(Default)]
pub struct Symbols {
    ids: FxHashMap<Arc<str>, u32>,
    texts: Vec<Arc<str>>,
}

impl Symbols {
    pub fn intern(&mut self, text: &Arc<str>) -> u32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        let id = u32::try_from(self.texts.len()).expect("fewer than 2^32 strings");
        self.texts.push(Arc::clone(text));
        self.ids.insert(Arc::clone(text), id);
        id
    }

    pub fn intern_str(&mut self, text: &str) -> u32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        self.intern(&Arc::from(text))
    }

    #[must_use]
    pub fn text(&self, id: u32) -> &str {
        &self.texts[id as usize]
    }

    fn value(&mut self, value: &Value) -> Val {
        match value {
            Value::Integer(n) => Val::Int(*n),
            Value::String(s) => Val::Sym(self.intern(s)),
        }
    }
}

/// A relation: rows stored flat, deduplicated, with indexes by which columns are known.
#[derive(Default)]
pub struct Rel {
    arity: usize,
    rows: Vec<Val>,
    /// Its rows, by their hashes: each row once.
    seen: hashbrown::HashTable<u32>,
    /// By a mask of known columns: the hash of their values, to the rows that have them.
    indexes: RefCell<FxHashMap<u64, Rc<Index>>>,
}

impl Rel {
    fn new(arity: usize) -> Self {
        Self {
            arity,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        if self.arity == 0 { self.seen.len() } else { self.rows.len() / self.arity }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn row(&self, at: usize) -> &[Val] {
        &self.rows[at * self.arity..(at + 1) * self.arity]
    }

    /// Adds `row`; whether it was new.
    fn insert(&mut self, row: &[Val]) -> bool {
        let hash = hash_masked(row, u64::MAX);
        let arity = self.arity;
        let rows = &self.rows;
        let same = |at: &u32| {
            let at = *at as usize;
            &rows[at * arity..(at + 1) * arity] == row
        };
        if self.seen.find(hash, same).is_some() {
            return false;
        }
        let at = u32::try_from(self.seen.len()).expect("fewer than 2^32 rows");
        let rows = &self.rows;
        self.seen.insert_unique(hash, at, |at| {
            let at = *at as usize;
            hash_masked(&rows[at * arity..(at + 1) * arity], u64::MAX)
        });
        self.rows.extend_from_slice(row);
        self.indexes.get_mut().clear();
        true
    }

    /// The index of its rows by the columns in `mask` (nonzero).
    fn index(&self, mask: u64) -> Rc<Index> {
        let mut indexes = self.indexes.borrow_mut();
        Rc::clone(indexes.entry(mask).or_insert_with(|| {
            let mut index: Index = FxHashMap::default();
            for at in 0..self.len() {
                index
                    .entry(hash_masked(self.row(at), mask))
                    .or_default()
                    .push(u32::try_from(at).expect("fewer than 2^32 rows"));
            }
            Rc::new(index)
        }))
    }
}

fn hash_masked(row: &[Val], mask: u64) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for (at, value) in row.iter().enumerate() {
        if mask & (1 << at) != 0 {
            h = mix(h, value);
        }
    }
    h
}

fn mix(h: u64, value: &Val) -> u64 {
    let v = match value {
        Val::Int(n) => (*n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        Val::Sym(s) => u64::from(*s).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ 1,
    };
    (h ^ v).wrapping_mul(0x0100_0000_01b3).rotate_left(29)
}

/// Relations by name, over the ones below.
pub struct Db<'b> {
    pub rels: FxHashMap<String, Rel>,
    below: Option<&'b Db<'b>>,
}

impl<'b> Db<'b> {
    #[must_use]
    pub fn new(below: Option<&'b Db<'b>>) -> Self {
        Self {
            rels: FxHashMap::default(),
            below,
        }
    }

    fn get(&self, name: &str) -> Option<&Rel> {
        self.rels
            .get(name)
            .or_else(|| self.below.and_then(|below| below.get(name)))
    }

    /// `facts`, interned.
    pub fn of_facts(facts: &FactSet, symbols: &mut Symbols) -> Self {
        Self::of_facts_read(facts, symbols, &|_| true)
    }

    /// Those of `facts` in relations `read` says are.
    pub fn of_facts_read(facts: &FactSet, symbols: &mut Symbols, read: &dyn Fn(&str) -> bool) -> Self {
        let mut db = Db::new(None);
        for (name, tuples) in facts.relations() {
            if !read(name) {
                continue;
            }
            let arity = tuples.first().map_or(0, Vec::len);
            let rel = db.rels.entry(name.to_owned()).or_insert_with(|| Rel::new(arity));
            if arity == 0 {
                rel.insert(&[]);
                continue;
            }
            // A file's facts are a set already: no row is looked for before it's added,
            // and nothing is ever added to them after.
            rel.rows.reserve(tuples.len() * arity);
            for tuple in tuples {
                rel.rows.extend(tuple.iter().map(|v| match v {
                    FactValue::Int(n) => Val::Int(*n),
                    FactValue::Str(s) => Val::Sym(symbols.intern(s)),
                }));
            }
        }
        db
    }
}

/// A term of a planned step.
#[derive(Debug, Clone)]
enum Arg {
    Const(Val),
    /// A slot bound by an earlier step.
    Bound(usize),
    /// A slot this step binds.
    Bind(usize),
    /// A slot bound earlier in this same atom: must equal it.
    Same(usize),
    Any,
    Expr(Expr),
    /// A slot this step binds to a column it looks up by: `Line` of `(Above + 1) = Line`.
    Key(usize, Expr),
}

#[derive(Debug, Clone)]
enum Expr {
    Val(Val),
    Slot(usize),
    Op(String, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone)]
enum Step {
    Scan {
        rel: String,
        args: Vec<Arg>,
        mask: u64,
        /// Nothing after it reads what it binds: one row that agrees is enough.
        exists: bool,
    },
    Not {
        rel: String,
        args: Vec<Arg>,
        mask: u64,
    },
    Test {
        name: String,
        left: Expr,
        right: Expr,
    },
}

/// A body, planned.
#[derive(Debug, Clone)]
struct Plan {
    steps: Vec<Step>,
    slots: usize,
    names: Vec<String>,
}

#[derive(Debug)]
pub struct Unsupported(pub String);

impl Plan {
    /// Plans `body`, ordering it by what `sizes` says of each relation: first what's
    /// most bound, then the smallest; a test or a negation as soon as it can run.
    fn new(
        body: &[Clause],
        keep: Option<&FxHashSet<String>>,
        symbols: &mut Symbols,
        size: &dyn Fn(&str) -> usize,
    ) -> Result<Self, Unsupported> {
        let mut names: Vec<String> = Vec::new();
        let mut bound: FxHashSet<String> = FxHashSet::default();
        let mut left: Vec<&Clause> = body.iter().collect();
        let mut steps = Vec::new();
        let slot = |names: &mut Vec<String>, var: &str| -> usize {
            if let Some(at) = names.iter().position(|n| n == var) {
                at
            } else {
                names.push(var.to_owned());
                names.len() - 1
            }
        };
        while !left.is_empty() {
            let ready = |clause: &Clause, bound: &FxHashSet<String>| match clause {
                Clause::Builtin { args, .. } => args
                    .iter()
                    .flat_map(Term::variables)
                    .all(|v| bound.contains(v)),
                Clause::Negated(atom) => atom.variables().iter().all(|v| bound.contains(*v)),
                Clause::Atom(_) => false,
            };
            if let Some(at) = left.iter().position(|c| ready(c, &bound)) {
                let clause = left.remove(at);
                match clause {
                    Clause::Builtin { name, args } => {
                        let [l, r] = args.as_slice() else {
                            return Err(Unsupported(format!("builtin {name}/{}", args.len())));
                        };
                        steps.push(Step::Test {
                            name: name.clone(),
                            left: expr(l, &mut names, symbols)?,
                            right: expr(r, &mut names, symbols)?,
                        });
                    }
                    Clause::Negated(atom) => {
                        let (args, mask) = atom_args(atom, &mut names, &mut bound, symbols, false)?;
                        steps.push(Step::Not {
                            rel: atom.predicate.clone(),
                            args,
                            mask,
                        });
                    }
                    Clause::Atom(_) => unreachable!(),
                }
                continue;
            }
            // The positive atom with the most known columns, then the smallest.
            let best = left
                .iter()
                .enumerate()
                .filter_map(|(at, c)| match c {
                    Clause::Atom(atom) => {
                        let known = atom
                            .args
                            .iter()
                            .filter(|t| match t {
                                Term::Const(_) => true,
                                Term::Var(v) => bound.contains(v),
                                Term::Call { .. } => t.variables().iter().all(|v| bound.contains(*v)),
                                Term::Wildcard => false,
                            })
                            .count();
                        Some((at, known, size(&atom.predicate)))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
            let Some((at, _, _)) = best else {
                return Err(Unsupported(format!(
                    "no safe order for {:?}",
                    left.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>()
                )));
            };
            let Clause::Atom(atom) = left.remove(at) else { unreachable!() };
            // An equality between a variable this atom binds and what's known becomes a
            // column to look up by, not a test after it.
            let mut keys: Vec<(String, Term)> = Vec::new();
            left.retain(|c| {
                let Clause::Builtin { name, args } = c else { return true };
                if name != "=" && name != "eq" {
                    return true;
                }
                let [l, r] = args.as_slice() else { return true };
                for (var, other) in [(l, r), (r, l)] {
                    if let Term::Var(v) = var
                        && !bound.contains(v)
                        && !keys.iter().any(|(k, _)| k == v)
                        && atom.args.iter().filter(|t| t.var_name() == Some(v)).count() == 1
                        && other.variables().iter().all(|o| bound.contains(*o))
                    {
                        keys.push((v.clone(), other.clone()));
                        return false;
                    }
                }
                true
            });
            let (mut args, mut mask) = atom_args(atom, &mut names, &mut bound, symbols, true)?;
            for (var, other) in keys {
                let at = atom.args.iter().position(|t| t.var_name() == Some(&var)).expect("in the atom");
                let Arg::Bind(slot) = args[at] else { unreachable!("a fresh variable") };
                args[at] = Arg::Key(slot, expr(&other, &mut names, symbols)?);
                mask |= 1 << at;
            }
            steps.push(Step::Scan {
                rel: atom.predicate.clone(),
                args,
                mask,
                exists: false,
            });
        }
        let _ = slot;
        // A scan none of whose bindings is read later, nor kept, only says a row exists.
        let kept: FxHashSet<usize> = match keep {
            Some(keep) => names.iter().enumerate().filter(|(_, n)| keep.contains(*n)).map(|(at, _)| at).collect(),
            None => (0..names.len()).collect(),
        };
        let mut read_later: FxHashSet<usize> = kept;
        for step in steps.iter_mut().rev() {
            let (binds, reads) = step_slots(step);
            if let Step::Scan { exists, .. } = step {
                *exists = binds.iter().all(|b| !read_later.contains(b));
            }
            read_later.extend(reads);
        }
        Ok(Self {
            slots: names.len(),
            steps,
            names,
        })
    }

    fn slot_of(&self, var: &str) -> Option<usize> {
        self.names.iter().position(|n| n == var)
    }
}

/// The slots `step` binds, and those it reads.
fn step_slots(step: &Step) -> (Vec<usize>, Vec<usize>) {
    fn expr_slots(e: &Expr, out: &mut Vec<usize>) {
        match e {
            Expr::Val(_) => {}
            Expr::Slot(s) => out.push(*s),
            Expr::Op(_, l, r) => {
                expr_slots(l, out);
                expr_slots(r, out);
            }
        }
    }
    let (mut binds, mut reads) = (Vec::new(), Vec::new());
    match step {
        Step::Scan { args, .. } | Step::Not { args, .. } => {
            for arg in args {
                match arg {
                    Arg::Bind(s) => binds.push(*s),
                    Arg::Key(s, e) => {
                        binds.push(*s);
                        expr_slots(e, &mut reads);
                    }
                    Arg::Bound(s) | Arg::Same(s) => reads.push(*s),
                    Arg::Expr(e) => expr_slots(e, &mut reads),
                    Arg::Const(_) | Arg::Any => {}
                }
            }
        }
        Step::Test { left, right, .. } => {
            expr_slots(left, &mut reads);
            expr_slots(right, &mut reads);
        }
    }
    (binds, reads)
}

fn expr(term: &Term, names: &mut Vec<String>, symbols: &mut Symbols) -> Result<Expr, Unsupported> {
    Ok(match term {
        Term::Const(v) => Expr::Val(symbols.value(v)),
        Term::Var(v) => Expr::Slot(
            names
                .iter()
                .position(|n| n == v)
                .ok_or_else(|| Unsupported(format!("unbound {v}")))?,
        ),
        Term::Call { name, args } => {
            let [l, r] = args.as_slice() else {
                return Err(Unsupported(format!("call {name}/{}", args.len())));
            };
            Expr::Op(
                name.clone(),
                Box::new(expr(l, names, symbols)?),
                Box::new(expr(r, names, symbols)?),
            )
        }
        Term::Wildcard => return Err(Unsupported("_ in an expression".into())),
    })
}

fn atom_args(
    atom: &Atom,
    names: &mut Vec<String>,
    bound: &mut FxHashSet<String>,
    symbols: &mut Symbols,
    binds: bool,
) -> Result<(Vec<Arg>, u64), Unsupported> {
    let mut args = Vec::with_capacity(atom.args.len());
    let mut mask = 0u64;
    let mut here: FxHashSet<String> = FxHashSet::default();
    for (at, term) in atom.args.iter().enumerate() {
        let arg = match term {
            Term::Const(v) => {
                mask |= 1 << at;
                Arg::Const(symbols.value(v))
            }
            Term::Wildcard => Arg::Any,
            Term::Var(v) if bound.contains(v) && !here.contains(v) => {
                mask |= 1 << at;
                Arg::Bound(names.iter().position(|n| n == v).expect("bound"))
            }
            Term::Var(v) if here.contains(v) => {
                Arg::Same(names.iter().position(|n| n == v).expect("bound here"))
            }
            Term::Var(v) => {
                if !binds {
                    return Err(Unsupported(format!("unbound {v} in a negation")));
                }
                here.insert(v.clone());
                let at = names.iter().position(|n| n == v).unwrap_or_else(|| {
                    names.push(v.clone());
                    names.len() - 1
                });
                Arg::Bind(at)
            }
            Term::Call { .. } => {
                mask |= 1 << at;
                Arg::Expr(expr(term, names, symbols)?)
            }
        };
        args.push(arg);
    }
    bound.extend(here);
    Ok((args, mask))
}

thread_local! {
    static REGEXES: RefCell<FxHashMap<String, Option<Regex>>> = RefCell::new(FxHashMap::default());
}

/// What a check's builtins need: the strings, and what each regex said of each.
pub struct Env {
    pub symbols: Symbols,
    matched: FxHashMap<(u32, u32), bool>,
}

impl Env {
    #[must_use]
    pub fn into_symbols(self) -> Symbols {
        self.symbols
    }

    #[must_use]
    pub fn new(symbols: Symbols) -> Self {
        Self {
            symbols,
            matched: FxHashMap::default(),
        }
    }

    fn eval(&self, e: &Expr, slots: &[Val]) -> Option<Val> {
        match e {
            Expr::Val(v) => Some(*v),
            Expr::Slot(s) => Some(slots[*s]),
            Expr::Op(op, l, r) => {
                let (Val::Int(l), Val::Int(r)) = (self.eval(l, slots)?, self.eval(r, slots)?) else {
                    return None;
                };
                match op.as_str() {
                    "+" => l.checked_add(r),
                    "-" => l.checked_sub(r),
                    "*" => l.checked_mul(r),
                    "/" => l.checked_div(r),
                    _ => None,
                }
                .map(Val::Int)
            }
        }
    }

    fn regex(&mut self, haystack: u32, pattern: u32) -> bool {
        if let Some(&m) = self.matched.get(&(haystack, pattern)) {
            return m;
        }
        // Compiled once per thread, as datafox does: patterns are the rules', not a file's.
        let m = REGEXES.with(|regexes| {
            let mut regexes = regexes.borrow_mut();
            let pattern = self.symbols.text(pattern);
            if !regexes.contains_key(pattern) {
                regexes.insert(pattern.to_owned(), Regex::new(pattern).ok());
            }
            regexes[pattern]
                .as_ref()
                .is_some_and(|r| r.is_match(self.symbols.text(haystack)))
        });
        self.matched.insert((haystack, pattern), m);
        m
    }

    fn test(&mut self, name: &str, l: Val, r: Val) -> bool {
        let ordered = matches!((l, r), (Val::Int(_), Val::Int(_)) | (Val::Sym(_), Val::Sym(_)));
        let cmp = || match (l, r) {
            (Val::Int(a), Val::Int(b)) => a.cmp(&b),
            (Val::Sym(a), Val::Sym(b)) => self.symbols.text(a).cmp(self.symbols.text(b)),
            _ => std::cmp::Ordering::Equal,
        };
        let strs = || match (l, r) {
            (Val::Sym(a), Val::Sym(b)) => Some((self.symbols.text(a), self.symbols.text(b))),
            _ => None,
        };
        match name {
            "=" | "eq" => l == r,
            "!=" => l != r,
            "<" | "lt" | "before" => ordered && cmp().is_lt(),
            "<=" | "lte" => ordered && cmp().is_le(),
            ">" | "gt" | "after" => ordered && cmp().is_gt(),
            ">=" | "gte" => ordered && cmp().is_ge(),
            "startsWith" => strs().is_some_and(|(h, n)| h.starts_with(n)),
            "endsWith" => strs().is_some_and(|(h, n)| h.ends_with(n)),
            "contains" => strs().is_some_and(|(h, n)| h.contains(n)),
            "notStartsWith" => strs().is_some_and(|(h, n)| !h.starts_with(n)),
            "notEndsWith" => strs().is_some_and(|(h, n)| !h.ends_with(n)),
            "notContains" => strs().is_some_and(|(h, n)| !h.contains(n)),
            "matchesRegex" | "notMatchesRegex" => {
                let (Val::Sym(h), Val::Sym(p)) = (l, r) else { return false };
                self.regex(h, p) == (name == "matchesRegex")
            }
            _ => false,
        }
    }
}

/// Runs `plan` over `db`, calling `each` with the slots of every solution.
fn run(plan: &Plan, db: &Db<'_>, env: &mut Env, each: &mut dyn FnMut(&[Val], &mut Env)) {
    let mut slots = vec![Val::Int(0); plan.slots];
    step(plan, 0, db, env, &mut slots, each);
}

fn key_of(args: &[Arg], mask: u64, slots: &[Val], env: &Env) -> Option<u64> {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for (at, arg) in args.iter().enumerate() {
        if mask & (1 << at) == 0 {
            continue;
        }
        let v = match arg {
            Arg::Const(v) => *v,
            Arg::Bound(s) => slots[*s],
            Arg::Expr(e) | Arg::Key(_, e) => env.eval(e, slots)?,
            _ => unreachable!("only known columns are in the mask"),
        };
        h = mix(h, &v);
    }
    Some(h)
}

/// Whether `row` agrees with what's known, binding what this step binds.
fn unify(args: &[Arg], row: &[Val], slots: &mut [Val], env: &Env) -> bool {
    for (arg, v) in args.iter().zip(row) {
        match arg {
            Arg::Const(c) => {
                if c != v {
                    return false;
                }
            }
            Arg::Bound(s) | Arg::Same(s) => {
                if slots[*s] != *v {
                    return false;
                }
            }
            Arg::Bind(s) => slots[*s] = *v,
            Arg::Any => {}
            Arg::Expr(e) => {
                if env.eval(e, slots) != Some(*v) {
                    return false;
                }
            }
            Arg::Key(s, e) => {
                if env.eval(e, slots) != Some(*v) {
                    return false;
                }
                slots[*s] = *v;
            }
        }
    }
    true
}

fn step(
    plan: &Plan,
    at: usize,
    db: &Db<'_>,
    env: &mut Env,
    slots: &mut Vec<Val>,
    each: &mut dyn FnMut(&[Val], &mut Env),
) {
    let Some(s) = plan.steps.get(at) else {
        each(slots, env);
        return;
    };
    match s {
        Step::Scan { rel, args, mask, exists } => {
            let Some(r) = db.get(rel) else { return };
            let Some(key) = key_of(args, *mask, slots, env) else { return };
            // A row binds this step's slots; the next row binds them again.
            let plan_next = at + 1;
            if *mask == 0 {
                for at in 0..r.len() {
                    if unify(args, r.row(at), slots, env) {
                        step(plan, plan_next, db, env, slots, each);
                        if *exists {
                            return;
                        }
                    }
                }
                return;
            }
            let index = r.index(*mask);
            let Some(rows) = index.get(&key) else { return };
            for &row in rows {
                if unify(args, r.row(row as usize), slots, env) {
                    step(plan, at + 1, db, env, slots, each);
                    if *exists {
                        return;
                    }
                }
            }
        }
        Step::Not { rel, args, mask } => {
            let found = db.get(rel).is_some_and(|r| {
                let Some(key) = key_of(args, *mask, slots, env) else { return false };
                let mut scratch = std::mem::take(slots);
                let found = if *mask == 0 {
                    (0..r.len()).any(|row| unify(args, r.row(row), &mut scratch, env))
                } else {
                    r.index(*mask).get(&key).is_some_and(|rows| {
                        rows.iter().any(|&row| unify(args, r.row(row as usize), &mut scratch, env))
                    })
                };
                *slots = scratch;
                found
            });
            if !found {
                step(plan, at + 1, db, env, slots, each);
            }
        }
        Step::Test { name, left, right } => {
            let (Some(l), Some(r)) = (env.eval(left, slots), env.eval(right, slots)) else {
                return;
            };
            if env.test(name, l, r) {
                step(plan, at + 1, db, env, slots, each);
            }
        }
    }
}

/// Evaluates `program`'s relations that `wanted` names (all if `None`) into a new layer
/// over `below`.
///
/// # Errors
/// If a body can't be planned.
pub fn evaluate<'b>(
    program: &Program,
    below: &'b Db<'b>,
    env: &mut Env,
    wanted: Option<&FxHashSet<String>>,
) -> Result<Db<'b>, Unsupported> {
    let mut db = Db::new(Some(below));
    for fact in &program.facts {
        let row: Vec<Val> = fact
            .args
            .iter()
            .map(|t| match t {
                Term::Const(v) => Ok(env.symbols.value(v)),
                _ => Err(Unsupported("a fact that isn't ground".into())),
            })
            .collect::<Result<_, _>>()?;
        db.rels
            .entry(fact.predicate.clone())
            .or_insert_with(|| Rel::new(row.len()))
            .insert(&row);
    }
    let needed = wanted.map(|w| closure(program, w));
    let strata = program
        .strata()
        .map_err(|e| Unsupported(format!("strata: {e}")))?;
    for stratum in strata {
        if let Some(needed) = &needed
            && !stratum.iter().any(|p| needed.contains(p))
        {
            continue;
        }
        let rules: Vec<&datafox::Rule> = program
            .rules
            .iter()
            .filter(|r| stratum.contains(&r.head.predicate))
            .collect();
        if rules.is_empty() {
            continue;
        }
        let recursive = rules.iter().any(|r| {
            r.body.iter().any(|c| match c {
                Clause::Atom(a) | Clause::Negated(a) => stratum.contains(&a.predicate),
                Clause::Builtin { .. } => false,
            })
        });
        // Semi-naive: after the first round, a recursive rule joins only what the last
        // round added, through one of its atoms of the stratum at a time.
        let mut delta: FxHashMap<String, Vec<Vec<Val>>> = FxHashMap::default();
        for rule in &rules {
            let tuples = solve(&rule.head, &rule.body, &db, env)?;
            let rel = db
                .rels
                .entry(rule.head.predicate.clone())
                .or_insert_with(|| Rel::new(rule.head.args.len()));
            for at in 0..tuples.len() {
                let t = tuples.row(at);
                if rel.insert(t) && recursive {
                    delta.entry(rule.head.predicate.clone()).or_default().push(t.to_vec());
                }
            }
        }
        while recursive && !delta.is_empty() {
            for (predicate, tuples) in &delta {
                let mut rel = Rel::new(tuples[0].len());
                for t in tuples {
                    rel.insert(t);
                }
                db.rels.insert(delta_name(predicate), rel);
            }
            let mut next: FxHashMap<String, Vec<Vec<Val>>> = FxHashMap::default();
            for rule in &rules {
                for (at, clause) in rule.body.iter().enumerate() {
                    let Clause::Atom(atom) = clause else { continue };
                    if !delta.contains_key(&atom.predicate) {
                        continue;
                    }
                    let mut body = rule.body.clone();
                    body[at] = Clause::Atom(Atom {
                        predicate: delta_name(&atom.predicate),
                        args: atom.args.clone(),
                    });
                    let tuples = solve(&rule.head, &body, &db, env)?;
                    let rel = db.rels.get_mut(&rule.head.predicate).expect("derived in round one");
                    for at in 0..tuples.len() {
                        let t = tuples.row(at);
                        if rel.insert(t) {
                            next.entry(rule.head.predicate.clone()).or_default().push(t.to_vec());
                        }
                    }
                }
            }
            for predicate in delta.keys() {
                db.rels.remove(&delta_name(predicate));
            }
            delta = next;
        }
    }
    Ok(db)
}

/// The predicates `wanted` reads, through `program`'s rules.
fn closure(program: &Program, wanted: &FxHashSet<String>) -> FxHashSet<String> {
    let mut needed = wanted.clone();
    loop {
        let before = needed.len();
        for rule in &program.rules {
            if needed.contains(&rule.head.predicate) {
                for c in &rule.body {
                    if let Clause::Atom(a) | Clause::Negated(a) = c {
                        needed.insert(a.predicate.clone());
                    }
                }
            }
        }
        if needed.len() == before {
            return needed;
        }
    }
}

fn delta_name(predicate: &str) -> String {
    format!("\u{394}{predicate}")
}

/// The head tuples `body` gives `head` over `db`.
fn solve(head: &Head, body: &[Clause], db: &Db<'_>, env: &mut Env) -> Result<Rel, Unsupported> {
    // What the head reads is kept; an aggregate counts distinct solutions, so it keeps all.
    let aggregates = head.args.iter().any(|t| matches!(t, HeadTerm::Aggregate { .. }));
    let keep: FxHashSet<String> = head
        .args
        .iter()
        .flat_map(|t| match t {
            HeadTerm::Term(term) => term.variables().into_iter().map(str::to_owned).collect::<Vec<_>>(),
            HeadTerm::Aggregate { variable, .. } => vec![variable.clone()],
        })
        .collect();
    let plan = Plan::new(
        body,
        (!aggregates).then_some(&keep),
        &mut env.symbols,
        &|p| db.get(p).map_or(0, Rel::len),
    )?;
    let terms: Vec<HeadArg> = head
        .args
        .iter()
        .map(|t| head_arg(t, &plan, &mut env.symbols))
        .collect::<Result<_, _>>()?;
    if !head.args.iter().any(|t| matches!(t, HeadTerm::Aggregate { .. })) {
        // Into a relation of its own, which keeps each row once without a row allocated.
        let mut out = Rel::new(terms.len());
        let mut row = Vec::with_capacity(terms.len());
        run(&plan, db, env, &mut |slots, env| {
            row.clear();
            for t in &terms {
                match t.value(slots, env) {
                    Some(v) => row.push(v),
                    None => return,
                }
            }
            out.insert(&row);
        });
        return Ok(out);
    }
    let rows = aggregate(head, &terms, &plan, db, env)?;
    let mut out = Rel::new(head.args.len());
    for row in rows {
        out.insert(&row);
    }
    Ok(out)
}

enum HeadArg {
    Plain(Expr),
    Agg(Aggregate, usize),
}

impl HeadArg {
    fn value(&self, slots: &[Val], env: &Env) -> Option<Val> {
        match self {
            Self::Plain(e) => env.eval(e, slots),
            Self::Agg(..) => None,
        }
    }
}

fn head_arg(t: &HeadTerm, plan: &Plan, symbols: &mut Symbols) -> Result<HeadArg, Unsupported> {
    let mut names = plan.names.clone();
    Ok(match t {
        HeadTerm::Term(term) => HeadArg::Plain(expr(term, &mut names, symbols)?),
        HeadTerm::Aggregate {
            aggregate,
            variable,
        } => HeadArg::Agg(
            *aggregate,
            plan.slot_of(variable)
                .ok_or_else(|| Unsupported(format!("unbound {variable}")))?,
        ),
    })
}

fn aggregate(
    head: &Head,
    terms: &[HeadArg],
    plan: &Plan,
    db: &Db<'_>,
    env: &mut Env,
) -> Result<Vec<Vec<Val>>, Unsupported> {
    // Distinct solutions over the named variables, grouped by the plain head terms.
    let mut solutions: FxHashSet<Vec<Val>> = FxHashSet::default();
    run(plan, db, env, &mut |slots, _| {
        solutions.insert(slots.to_vec());
    });
    let mut groups: FxHashMap<Vec<Val>, Vec<FxHashSet<Val>>> = FxHashMap::default();
    let mut sums: FxHashMap<Vec<Val>, Vec<i64>> = FxHashMap::default();
    let aggs: Vec<(usize, Aggregate, usize)> = terms
        .iter()
        .enumerate()
        .filter_map(|(at, t)| match t {
            HeadArg::Agg(a, s) => Some((at, *a, *s)),
            HeadArg::Plain(_) => None,
        })
        .collect();
    for slots in &solutions {
        let Some(group): Option<Vec<Val>> = terms
            .iter()
            .filter_map(|t| match t {
                HeadArg::Plain(e) => Some(env.eval(e, slots)),
                HeadArg::Agg(..) => None,
            })
            .collect()
        else {
            continue;
        };
        let sets = groups
            .entry(group.clone())
            .or_insert_with(|| vec![FxHashSet::default(); aggs.len()]);
        let sum = sums.entry(group).or_insert_with(|| vec![0; aggs.len()]);
        for (i, (_, a, s)) in aggs.iter().enumerate() {
            sets[i].insert(slots[*s]);
            if let (Aggregate::Sum, Val::Int(n)) = (a, slots[*s]) {
                sum[i] += n;
            }
        }
    }
    let mut out = Vec::new();
    for (group, sets) in groups {
        let mut plain = group.into_iter();
        let mut row = Vec::with_capacity(head.args.len());
        let mut ok = true;
        for t in terms {
            match t {
                HeadArg::Plain(_) => row.push(plain.next().expect("a plain term")),
                HeadArg::Agg(..) => {
                    let i = aggs.iter().position(|(at, ..)| *at == row.len()).expect("an aggregate");
                    let (_, a, _) = aggs[i];
                    let ints = || sets[i].iter().filter_map(|v| match v {
                        Val::Int(n) => Some(*n),
                        Val::Sym(_) => None,
                    });
                    let v = match a {
                        Aggregate::Count => Some(Val::Int(sets[i].len() as i64)),
                        Aggregate::Sum => None,
                        Aggregate::Min => ints().min().map(Val::Int),
                        Aggregate::Max => ints().max().map(Val::Int),
                    };
                    match v {
                        Some(v) => row.push(v),
                        None => ok = false,
                    }
                }
            }
        }
        if ok {
            out.push(row);
        }
    }
    let _ = sums;
    Ok(out)
}

/// The distinct bindings of `variables` that `queries` find over `db`.
///
/// # Errors
/// If a query can't be planned.
pub fn answers(
    queries: &[Query],
    variables: &[String],
    db: &Db<'_>,
    env: &mut Env,
) -> Result<Vec<Vec<(String, Val)>>, Unsupported> {
    let mut seen: FxHashSet<Vec<Val>> = FxHashSet::default();
    let mut found = Vec::new();
    for query in queries {
        let body = query.clauses();
        let keep: FxHashSet<String> = variables.iter().cloned().collect();
        let plan = Plan::new(&body, Some(&keep), &mut env.symbols, &|p| db.get(p).map_or(0, Rel::len))?;
        let slots: Vec<(String, usize)> = variables
            .iter()
            .filter_map(|v| Some((v.clone(), plan.slot_of(v)?)))
            .collect();
        run(&plan, db, env, &mut |s, _| {
            let key: Vec<Val> = slots.iter().map(|(_, at)| s[*at]).collect();
            if seen.insert(key.clone()) {
                found.push(slots.iter().map(|(n, _)| n.clone()).zip(key).collect());
            }
        });
    }
    Ok(found)
}
