# RFD0003 - More rules: programs, facts, revisions and types

- Feature Name: `more_rules`
- Status: Accepted (by `leostera`, 2026-11-24, "go ahead and implement all of these")
- Author: `leostera`
- Start Date: `2026-11-24`
- Updated: `2026-11-24`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil's rules can say what a graph of names lets them say: what refers to
what, what's inside what, what's in a cycle. The rules people want next
need four things it doesn't have:

1. **Programs.** A rule file can define relations of its own, recursively
   (`reaches`), with counts (`items(M, count(S))`), and state facts
   (`layer("app::http", 3).`). `.anvil/lib/*.dl` shares definitions
   between rules.
2. **Facts about bodies, signatures and manifests.** Hashes of function
   bodies (copies), functions that only forward, sizes, parameter and
   return types, fields, doc comments, literals, and Cargo dependencies.
3. **Revisions.** `anvil check --base main` gives rules the base's facts
   as `base:*` relations (ratchets: no new callers of `legacy`), and
   accepts the violations the base already had. A committed baseline
   (`.anvil/baseline.json`) does the same without a base.
4. **Types.** With rust-analyzer, method calls resolve to what they call
   (`rust:method_target`): `unwrap` on a `Result` is not `unwrap` on an
   `Option`, and "only `Store` calls `Connection::execute`" is a rule.

## Motivation

The slop RFD0001 is about (copies, wrappers that only forward, a second
way to do one thing, layers that leak) is mostly invisible to a graph of
names. A copied function refers to the same things as the original; a
forwarding wrapper is one edge. Rules about them need facts about what a
function's body *is*, not only what it names.

Other rules need more of the language: "a handler never reaches
`std::fs`" is reachability, a transitive closure that only anvil could
compute until now; "a module has at most 40 items" is a count; "`http`
is above `domain`" is better stated once, as data, than as a query per
pair of layers.

And no project adopts a rule without a way to keep its existing
violations: rust-analyzer breaks two simple rules 183 times. Ratchets
(no new callers of a module being replaced, no new `unwrap`s) and
baselines are how rules get adopted.

## Goals

- Every rule in RFD0001's and this RFD's examples is a rule file anvil
  runs, and anvil keeps the ones that apply to it.
- A check whose rules use none of the new relations costs what it did.
- Recursive rules terminate and are stratified: a rule that negates or
  counts what depends on itself is an error that says where.
- A check with `--base` gives the same answer for violations the base
  doesn't have as one without it.

## Non-goals

- A type-checked frontend of anvil's own. Types come from rust-analyzer,
  through SCIP, for the facts that need them.
- Rules over macro-expanded code (derives, `macro_rules!` bodies).
- Fixes. A violation says what and where; the agent or person fixes it.

## Guide-level explanation

### Programs

A rule file is a program: facts and rules, ending in the query whose
answers are violations.

```prolog
% `http` is above `domain`, which is above `store`: nothing refers up.
layer("app::http", 3).
layer("app::domain", 2).
layer("app::store", 1).

in_layer(S, L) :- layer(M, L), within(S, M).

ref(From, To, _, File, Line), in_layer(From, A), in_layer(To, B), A < B
```

Rules are recursive, and their heads can count, sum, or take a minimum
or maximum of a variable, grouped by the others:

```prolog
% A handler never reaches the file system.
calls(F, G) :- ref(F, G, call, _, _).
reaches(F, G) :- calls(F, G), within(F, "app::http").
reaches(F, H) :- reaches(F, G), calls(G, H).

reaches(F, To), startsWith(To, "std::fs::"), defined_at(F, File, Line)
```

```prolog
% A module holds at most 40 items.
items(M, count(S)) :- parent(S, M), symbol(M, module, _).

items(M, N), N > 40, defined_at(M, File, Line)
```

`.anvil/lib/*.dl` holds facts and rules (no query) that every rule can
use: layers, what counts as test code, crates grouped by job.

### New facts

```prolog
% Two functions with the same body, renamed or not.
rust:body_shape(A, H), rust:body_shape(B, H), A < B,
rust:lines(A, N), N >= 5, defined_at(A, File, Line)
```

```prolog
% A function that only calls another with its own arguments.
rust:forwards(F, G), defined_at(F, File, Line)
```

```prolog
% Booleans say less than an enum would.
rust:param(F, _, Name, "bool"), rust:visibility(F, pub), defined_at(F, File, Line)
```

### Revisions

```console
$ anvil check --base origin/main
```

checks the working tree and, for the rules, also the base. `base:ref`,
`base:rust:visibility` and every other relation are the base's:

```prolog
% No new callers of `legacy`: it's being replaced.
ref(From, To, _, File, Line), within(To, "app::legacy"), !within(From, "app::legacy"),
!base:ref(From, To, _, _, _)
```

A violation the base also has is reported as existing and doesn't fail
the check: a change is held to not making things worse. A rule that
names a `base:` relation needs `--base`; without one it's skipped and
the report says so.

`anvil baseline` writes `.anvil/baseline.json`, the violations a project
accepts for now; `anvil check` reports them as baselined and fails only
on others, and says which baselined ones are gone so the file shrinks.

### Types

```prolog
% Only `Store` executes SQL.
rust:method_target(From, "sqlx::query::Query::execute", File, Line), !within(From, "app::store")
```

A rule naming `rust:method_target` runs rust-analyzer (`rust-analyzer
scip`) over the project, cached until a file changes. Without
rust-analyzer on `PATH` (or `ANVIL_RUST_ANALYZER`) such a rule is an
error, not a pass.

## Reference-level explanation

### Architecture and boundaries

```text
datafox            + programs: rules, recursion, aggregates, facts; parse_program
crates/
├── anvil-cache    Inputs over a Source: the worktree, or a git tree
├── anvil-rust     + bodies, signatures, literals, docs; Cargo facts
├── anvil-scip     rust-analyzer's SCIP index, as anvil facts (new)
├── anvil-check    rule files as programs; .anvil/lib; base: relations;
│                  baselines; existing violations
└── anvil          check --base, baseline
```

### Programs (datafox)

Statements end with `.`; the query doesn't. A file is any number of
facts and rules, then queries separated by `;` (as today):

```text
fact   := atom "."                       % ground
rule   := head ":-" clause ("," clause)* "."
head   := predicate "(" (term | agg "(" Variable ")") ("," ...)* ")"
agg    := count | sum | min | max
```

- **Range restriction**: every head variable is bound by a positive body
  atom; every variable of a negated atom is.
- **Stratification**: predicates are grouped into strongly connected
  components of the dependency graph. A negated or aggregated dependency
  inside a component is an error naming both predicates. Components are
  evaluated bottom up.
- **Semi-naive evaluation**: each round evaluates every rule once per
  recursive body atom, with that atom reading only the previous round's
  new tuples, until a round adds nothing.
- **Aggregates** group by the head's other terms; `count` counts distinct
  values, `sum`/`min`/`max` read integers.
- Derived relations live in memory over the caller's store
  (`Layered`), and are themselves a store, so programs layer.

Only the relations some query needs, transitively, are evaluated.

### Rule files in anvil

- `.anvil/lib/*.dl` are programs without queries, shared by every rule;
  `.anvil/rules/<name>.dl` are programs with queries.
- A predicate used but neither known to anvil nor defined in the file or
  the lib is an error, with "did you mean"; so is one used with another
  arity than it's defined with.
- The lib's relations are evaluated once per check; a rule's own, once
  per rule.

### New facts

| relation | meaning |
|---|---|
| `rust:lines(F, N)` | a function's lines, from its signature to its closing brace |
| `rust:params(F, N)` | its parameters, `self` included |
| `rust:nesting(F, N)` | its deepest nesting of blocks, branches, loops and closures |
| `rust:param(F, I, Name, Type)` | parameter `I` (0-based, `self` first): its pattern and type, as written, without spaces |
| `rust:returns(F, Type)` | its return type as written; `()` when none |
| `rust:field(S, I, Name, Type)` | a struct's or variant's field `I`: its name (or `I`) and type |
| `rust:literal(S, Kind, Text, File, Line)` | a literal written in `S`, outside macro calls: `str` (its value, up to 100 characters), `int` or `float` (its digits) |
| `rust:body_hash(F, H)` | the hash of a function body's tokens |
| `rust:body_shape(F, H)` | the same, with every identifier and literal replaced by a placeholder |
| `rust:forwards(F, G)` | `F`'s body is one call of the path `G` (resolved), passing `F`'s parameters in order |
| `rust:delegates(F, M)` | the same, as a method call `.M(...)` on `self` or a field of it |
| `cargo:package(P, Dir)` | a workspace member, its directory relative to the root (`.` for the root) |
| `cargo:dependency(P, Name, Kind, Source)` | a dependency, by the name code uses; `normal`, `dev` or `build`; `registry`, `path` or `git`, after `workspace = true` is looked up |

A doc comment is already `rust:attribute(S, "doc")`, and a package's crates
are already `rust:crate(C, Package, Kind)`, so neither has a relation of its
own.

Body facts are part of the per-file summary, cached by content; the
summary's version changes, so every cache entry is computed once more.
Measured on rust-analyzer (5 interleaved runs, M4 Pro): facts 887k → 1.10M,
cache 9.4 → 12.3 MB, a cold check 596 → 652 ms and a cached one 266 →
277 ms (medians; `bench/results/*-facts-cost.txt`).

### Revisions

- A `Source` is what a check reads: the worktree, or a git tree
  (`git ls-tree -r` once, `git cat-file --batch` for blobs). `Inputs`
  reads through one; the file cache keys by content, so a base whose
  files the cache has seen costs their reads, not their parses.
- With `--base REV`, the base is analyzed, its facts are renamed
  `base:<relation>`, and the rules run over both. Every rule also runs
  over the base alone; a violation of the working tree that the base has
  (same rule, same bindings but `File` and `Line`) is `existing`.
- `.anvil/baseline.json` lists accepted violations by the same identity,
  with counts. `anvil baseline` writes it from a check. Baselined and
  existing violations don't fail a check; both are in the report.

As built:

- The base's tree is extracted with `git archive` (which writes nothing
  to the repository) into `~/.anvil/bases/<commit>`, once, and analyzed
  as a worktree of the same project, so the project's cache serves its
  unchanged files. On rust-analyzer the first `--base` extracts 28 MB in
  0.6 s; after that a check with `--base` costs two cached checks
  (0.63 s against 0.27 s).
- `--base` checks in the process: `anvil server` keeps one report per
  project, of its working tree. The baseline is read through `Inputs`, so
  the server sees it change.
- A violation's status (`new`, `existing`, `baselined`) is in the JSON
  report; people see the new ones, and a line counting the rest.

### Types

- `anvil-scip` runs `rust-analyzer scip <root>` to a temporary file and
  reads the index (the `scip` crate's protobuf types).
- A method call's occurrence (its file, line and column) is matched to
  the `rust:method_call` anvil found there; its symbol becomes the
  target. A target in the workspace is named as anvil names it, by its
  definition's location; one outside it by the SCIP descriptors
  (`core::result::Result::unwrap`).
- The facts are cached by the digest of every input the check read; a
  check runs rust-analyzer only when one changed.

### Lifecycle and failure semantics

- A program that isn't stratifiable, or names an unknown relation, fails
  the check before any extraction, as a broken rule does today.
- A base that isn't a revision, or a tree git can't read, is an error.
- rust-analyzer missing or failing is an error for the rules that need
  it, with its stderr.

### Invariants

- Programs: a derived relation is the least fixpoint of its rules over
  the facts below it; evaluation order doesn't change it.
- A check without `--base`, a baseline, or rules naming new relations
  gives the answer it gave before.
- A violation is never both new and existing (or baselined).

### Security, privacy, and observability

rust-analyzer runs build scripts and proc macros, as `cargo check`
does; a rule naming a precise relation opts a project into that. The
report's stages time the library (`library`) and each rule (`evaluate.<rule>`),
and include `base` and `scip` when they ran.

### Rollout and validation

- datafox: tests for recursion (transitive closure), stratification
  errors, aggregates, facts, and layering.
- anvil-rust: fixture tests for every new fact.
- anvil-check: tests for lib definitions, arity errors, base relations,
  existing and baselined violations.
- anvil keeps its new rules on itself; bench shows the cost of a check
  is unchanged when rules don't use the new relations.

## Drawbacks

- Recursive rules can be expensive: an unbounded closure over every call
  is quadratic. Rules should start from what they're about (a handler)
  rather than close over everything.
- Text types and shapes are approximations: `Result<T, Error>` and
  `Result<T>` are different strings.
- `--base` analyzes the project twice.
- The precise facts cost a rust-analyzer run: seconds on anvil, minutes
  on rust-analyzer itself.

## Rationale and alternatives

### Proposed design

Recursion, aggregates and facts go into datafox because they're the
language's, not anvil's: every relation anvil precomputes today
(`within`, `fan_in`, `scc`) is a special case of them. The rest are
facts, and rules stay the only policy.

### Simpler or narrower approach

Precompute every closure and count anvil might want, as it does for
`within` and `fan_in`. Every new rule would wait on anvil.

### Other alternatives considered

- **A general-purpose rule language** (Rego, CEL): no recursion, and
  rules about graphs are recursive.
- **Soufflé**: a fine Datalog, but a C++ toolchain and a process per
  check; datafox is already in the process.
- **rustc's own analysis** (a driver): exact, but tied to a nightly
  toolchain and a full build; rust-analyzer is what editors already run.

### Do nothing

Rules stay limited to names, and no existing project can adopt one.

## Prior art

- **Soufflé, LogicBlox**: stratified Datalog with aggregates in heads.
- **CodeQL**: recursive predicates over a code database, with libraries.
- **ESLint and detekt baselines**; **Betterer** for ratchets.
- **SCIP** (Sourcegraph): a language-neutral index of definitions and
  references, which rust-analyzer emits.

## Unresolved questions

### During implementation

- Whether `rust:body_shape` needs a minimum size to keep trivial bodies
  (`{ self.0 }`) from matching each other; rules can filter by
  `rust:lines` meanwhile.

### Out of scope

- Incremental evaluation of programs between checks.

## Future possibilities

- More precise relations from SCIP: implementations of traits across
  crates, references from macro expansions.
- Rules over other languages' facts, once there are frontends.
