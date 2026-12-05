# RFD0001 - anvil: a program's graph, and the rules it keeps

- Feature Name: `anvil`
- Status: Accepted (by `leostera`, 2026-11-24, "go ahead and implement this")
- Author: `leostera`
- Start Date: `2026-11-24`
- Updated: `2026-11-24`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

`anvil` extracts the graph of a program (its symbols, what contains what,
and what refers to what) and checks rules written in Datalog against it.
A rule is a query in `.anvil/rules/<rule>.dl`; every answer to it is a
violation. `anvil check` extracts the graph, runs every rule and reports
the violations, fast enough to run after every agent turn: `pi-anvil`
does that, and hands the agent the violations its turn introduced so it
fixes them before it stops. The first frontend reads Rust; the graph and
the rules' core relations are language-agnostic, and each language adds
relations of its own (`rust:trait_impl`, `rust:visibility`).

## Motivation

Agents, and people in a hurry, add code instead of reusing it. Reaching
for something far away in the codebase feels riskier than writing a local
copy, so a codebase grows twenty ways to read an environment variable,
wrappers that only forward, traits with one implementation, and modules
that depend on each other in a cycle. Each one is locally reasonable and
none is caught by a compiler, a formatter or a linter that looks at one
file at a time: they are properties of the program's graph.

The fix is to state those properties once and check them on every change:

- "Modules don't depend on each other in a cycle."
- "Only `config` reads environment variables."
- "`domain` never depends on `http`."
- "A trait with a single implementation is a smell."

Tools that check rules like these exist (dependency-cruiser, import-linter,
ArchUnit, Nx module boundaries, Bazel visibility), but each is tied to one
language and one kind of rule, and none is fast and incremental enough to
sit in an agent's edit loop. CodeQL and Glean show the general shape:
extract facts, query them with a Datalog. anvil takes that shape, keeps it
small, and makes the loop cheap.

## Goals

- A graph model that nests: every symbol is a node, and every node is a
  graph of its children, with its children's edges lifted to it.
- Rules as Datalog queries over that graph, in files the project owns.
- `anvil check` with readable and JSON output, and an exit code CI can use.
- A check fast enough for every agent turn: per-file extraction results
  kept in a content-addressed cache shared by every worktree, branch and
  CI run of a project.
- A pi extension that runs the check when a turn settles and asks the
  agent to fix what it introduced.
- Dogfooding: anvil checks itself with its own rules.

## Non-goals

- Type-checked precision for Rust. The first frontend is syntactic: it
  resolves names through the module system, not through type inference.
  What that misses is listed below and is visible in the facts.
- Rule recursion. Datafox, the Datalog engine, has no rules yet; the
  relations a rule would need recursion for (transitive containment,
  cycles) are computed by anvil and handed to it as facts.
- Fixing violations. anvil reports; the agent or the person fixes.
- Languages other than Rust, for now.

## Guide-level explanation

### The graph

A program is a tree of **symbols**: crates contain modules, modules
contain items (functions, structs, traits, impls...), impls and traits
contain their functions. Every symbol has an id, which is its path:
`anvil_graph::Graph`, `anvil_graph::Graph::lift`,
`<anvil_graph::Graph as std::fmt::Display>::fmt`.

A **reference** is an edge from the innermost symbol a name is written in
to the symbol the name resolves to: `anvil::check::run` calls
`anvil_rules::Rules::load`, so there is a `call` edge between them, at
`crates/anvil/src/check.rs:12`.

Every symbol is also a graph: the graph of its children. An edge between
two symbols anywhere in the tree is **lifted** to their lowest common
ancestor, as an edge between the two children of that ancestor that
contain them. If `a::x::f` calls `b::g`, then inside the crate root, `a`
depends on `b`; inside nothing else, because `a::x` and `b` only meet at
the root. That is what "the module graph" means at every level, and a
cycle at any level is a cycle between siblings.

### Rules

A rule is a file in `.anvil/rules/`, named for the rule:

```prolog
% Modules must not depend on each other in a cycle.
%
% None of a cycle's modules can be understood, tested or moved without
% the others. Move what they share into a module they both depend on.
scc(Parent, Scc, _), scc_member(Scc, Module), symbol(Module, module, _),
defined_at(Module, File, Line)
```

The leading comment's first paragraph is the rule's summary; the rest is
its help. The query is [datafox](https://github.com/leostera/datafox)
Datalog: a conjunction of atoms, negations (`!atom(...)`), comparisons
(`A != B`, `N > 1`) and string builtins (`startsWith(S, "std::env")`).
Several queries can be separated by `;`. Every answer is a violation, and
is reported with its bindings and a location: the `File` and `Line`
variables if the query binds them, else where the first symbol it binds
is defined.

### Checking

```console
$ anvil check
error[env-chokepoint]: Only `anvil_cache::home` reads environment variables.
  --> crates/anvil/src/main.rs:31
   = From: anvil::main, To: std::env::var

1 violation (1 error) from 3 rules, in 21ms
```

`anvil check` exits 1 if any `deny` rule has a violation, 0 otherwise,
and 2 if it couldn't check. `--format json` prints the same report as one
JSON object. `anvil query '<datalog>'` answers an ad-hoc query, and
`anvil facts` prints the facts the rules see.

### Configuration

`anvil.toml`, at the project root, is optional:

```toml
[project]
# The cache's project id. Default: the Git repository's root commit.
id = "anvil"

[files]
# Excluded from the program, on top of .gitignore. Globs, relative to the
# project root.
exclude = ["**/fixtures/**"]

[rules]
# Where the rules are.
dir = ".anvil/rules"
# Rules whose violations are reported but don't fail the check.
warn = ["single-impl-trait"]
# Rules that aren't run.
off = []
```

### In the agent loop

`packages/pi-anvil` is a pi extension. At the start of a run it records
the violations already there; when the run is about to settle, it checks
again and, if the run introduced violations, hands them to the agent and
asks it to continue. The original extension allowed three attempts.
RFD0004 supersedes that behavior: one correction per user prompt, and a
failed or timed-out check lets the agent finish.

## Reference-level explanation

### Architecture and boundaries

```text
crates/
├── anvil-graph   the language-agnostic model: symbols, containment, references,
│                 lifting, strongly connected components, and the core facts
├── anvil-rust    the Rust frontend: Cargo workspaces, per-file extraction (syn),
│                 and name resolution into a Graph plus rust:* facts
├── anvil-cache   ~/.anvil: content-addressed per-file results and per-worktree
│                 stat indexes
├── anvil-check   anvil.toml, rules, and their evaluation with datafox
└── anvil         the CLI
packages/
└── pi-anvil      the pi extension
```

Each frontend turns a project into an `anvil_graph::Graph` and a set of
language facts. Everything after that (lifting, components, the core
facts, rules) is shared.

### The core relations

| Relation | Meaning |
|---|---|
| `symbol(S, Kind, Name)` | `S` is a symbol. Kinds: `crate`, `module`, `function`, `struct`, `enum`, `variant`, `union`, `trait`, `impl`, `type`, `const`, `static`, `macro`, `external` |
| `parent(S, Parent)` | `S` is written directly in `Parent` (named `contains(Parent, Child)` until RFD0003: datafox's `contains` is a string builtin, so rules could never read it) |
| `within(S, Ancestor)` | `S` is `Ancestor` or written anywhere in it |
| `module_of(S, M)` | `M` is the innermost module strictly containing `S` |
| `defined_at(S, File, Line)` | where `S` is defined (files relative to the project root) |
| `ref(From, To, Kind, File, Line)` | a name in `From` resolves to `To`. Kinds: `use`, `call`, `type`, `value`, `macro`, `impl`, `method` |
| `fan_in(S, N)` | `N` distinct symbols refer to `S` |
| `dep(Parent, From, To)` | children `From` and `To` of `Parent` are joined by a lifted edge |
| `scc(Parent, Scc, Size)` | a cycle: a strongly connected component of `Parent`'s `dep` graph, of `Size` (more than one) children |
| `scc_member(Scc, S)` | `S` is in component `Scc` |

Symbols outside the project are `external`, with their path as written
and resolved (`std::env::var`), and every prefix of it as their
ancestors, so `within(T, "std::env")` works.

Lifting uses every reference kind except `method` (see below). An edge
from a symbol to one of its own descendants (a module re-exporting its
child's item) lifts to nothing: it never joins two siblings.

### The Rust relations

| Relation | Meaning |
|---|---|
| `rust:crate(C, Package, Target)` | crate `C` is `Package`'s `lib`, `bin`, `test`, `example` or `bench` target |
| `rust:visibility(S, Vis)` | `pub`, `pub(crate)`, `pub(super)`, `pub(in path)` or `private` |
| `rust:trait_impl(Impl, Type, Trait)` | `Impl` implements `Trait` for `Type` |
| `rust:inherent_impl(Impl, Type)` | `Impl` is an inherent impl of `Type` |
| `rust:impl_count(Trait, N)` | a workspace trait with `N` impls in the workspace |
| `rust:attribute(S, Path)` | `S` has the attribute `#[Path...]` |
| `rust:derive(S, Trait)` | `S` derives `Trait` (as written) |
| `rust:test_only(S)` | `S` is under `#[cfg(test)]` or is a `#[test]` |
| `rust:unsafe(S)` | `S` is an `unsafe fn` or contains an `unsafe` block |
| `rust:method_call(From, Name, File, Line)` | `From` calls a method `.Name(...)` |
| `rust:method_target(From, Target, File, Line)` | that call calls `Target`, by rust-analyzer (RFD0003) |
| `rust:unresolved(From, Path, File, Line)` | a path in `From` anvil couldn't resolve |

### Extracting Rust

1. **Workspace.** The root `Cargo.toml`'s workspace members (globs
   expanded) and the root package, if any. Each package's targets come
   from its manifest and Cargo's conventions (`src/lib.rs`,
   `src/main.rs`, `src/bin/*`, `tests/*.rs`, `examples/*`, `benches/*`),
   and its dependencies (renames included) are its extern crates.
2. **Files.** From each target's root file, `mod` declarations are
   followed to their files (`foo.rs`, `foo/mod.rs`, `#[path]`). A file
   is parsed with `syn` into a **file summary**: its items, `use`
   declarations, paths with their kind and line, method calls and
   attributes. A summary depends only on the file's bytes, not on where
   the file is in the module tree, so it is cached by content.
3. **Resolution.** Summaries are assembled into the module tree, and
   every path is resolved the way rustc's name resolution would:
   `crate`, `self`, `super` and `Self`; names declared in enclosing
   function bodies, then the module's items, then its named imports,
   then its glob imports, then extern crates. Imports are resolved
   through re-exports to the definition. `Type::assoc` looks in the
   type's impls; `Trait::item` in the trait.

What syntactic resolution can't see, by design for now:

- **Method calls** (`x.lift()`) need the receiver's type. They are kept
  as `rust:method_call`, and as `method` references to every workspace
  method of that name (an over-approximation, so "unused" rules don't
  report a used method). Lifting ignores them.
- **Macro expansions.** Code a macro generates is not seen. Paths
  written inside a macro call's arguments are, when the arguments parse
  as expressions, and otherwise by scanning the tokens for paths.
- **`cfg`.** Every configuration is included.
- **The prelude and primitives** (`Vec`, `Option`, `u8`) are not
  references.

The frontend is the only part that knows Rust, so a precise one (from
rust-analyzer's SCIP output, or rust-analyzer as a library) can replace
it without changing the graph, the facts or the rules.

### The cache

```text
$ANVIL_HOME (default ~/.anvil)
└── cache/<project-id>/
    ├── files/<extractor>/<ab>/<digest>   file summaries, by content
    └── trees/<digest of the root path>   one worktree's stat index
```

- **Project id.** `project.id` from `anvil.toml`, else the Git
  repository's root commit (the same in every clone, worktree and CI
  checkout), else the digest of the project's path.
- **File summaries** are keyed by the BLAKE3 digest of the file's bytes,
  under the extractor's key: the summary format's version and anvil's
  version (and, in debug builds, the binary's size and mtime, so a
  rebuild never reads a stale summary). Two worktrees, two branches or a
  CI run with the same file share its summary.
- **Stat index.** Per worktree, each file's `stat` and digest, so an
  unchanged file is not read. A `stat` is trusted only when it was taken
  more than 2 seconds after the file's own timestamps (Git's racy-index
  rule), and `ctime` is part of it, so a tool that restores an old mtime
  can't hide a change.
- Every cache file is `postcard` behind a BLAKE3 checksum, written to a
  temporary file and renamed. Anything missing, corrupt or unwritable is
  a miss or is skipped: the cache saves work, it never changes an answer.

This follows `oxc_cache` (oxc's `crates/oxc_cache`, written for
`oxfmt --cache`), with one difference: oxc keys results by the running
binary's digest, which a CI machine and a laptop never share; anvil
keys them by the summary format's version, which they do.

### Evaluation and reporting

The graph's core facts and the frontend's facts go into one datafox
`InMemoryStorage`, and each enabled rule's queries run against it. A row
is a violation: `rule`, `severity`, `summary`, `file`, `line` and the
row's bindings (constants and variables, in the order the query names
them). Rules are loaded and parsed before anything is extracted, so a
broken rule fails the check before any work.

### Invariants

- A file summary depends only on the file's bytes and the extractor's key.
- Every symbol except a crate or an external root has exactly one parent,
  and `within` is the reflexive, transitive closure of `parent`.
- `dep(P, A, B)` implies `parent(A, P)`, `parent(B, P)` and `A != B`.
- A cache failure never changes a check's result.
- `anvil check`'s exit code is 1 exactly when a `deny` rule has a
  violation.

### Security, privacy, and observability

anvil reads the project and writes only under `$ANVIL_HOME`. Rules are
code the project ships: they run in datafox, which only reads facts.
Cache files hold source-derived names and paths; they live in the
user's home and are shared only when the user shares them (a CI cache).

### Rollout and validation

- Unit tests for resolution, lifting and components on fixture crates.
- `anvil check` on anvil itself, with its own rules, in `cargo test`.
- Timings on anvil and on a large workspace, cold and cached.

Measured (`bench/`, p50 of 5 runs of the `anvil check` process, Apple M4
Pro): a cached check of rust-analyzer (953 files, 882 thousand facts)
went from 1,381 ms to 494 ms by converting only the relations rules read
and indexing their columns lazily, then to 244 ms after profiling
(`bench/results/2026-11-24T16-*`, at a load of 15 to 21 from another
benchmark); 206 ms on a quieter machine (`2026-11-24T17-34-08-680Z`).
That is close to the 200 ms target; `anvil server` (RFD0002) takes an
unchanged project to 16 ms.

## Drawbacks

- A syntactic frontend reports what it can resolve, not what rustc
  resolves. A rule about method calls or macro-generated code needs the
  precise frontend.
- Datafox without rules makes some rules impossible to write until anvil
  computes the relation they need.
- Another config file and another directory in every project.

## Rationale and alternatives

### Proposed design

The rules, not the extractor, are the product: a project states what
must stay true, and anvil keeps it true on every change. A syntactic,
per-file frontend makes every change cost what the change touched, which
is what an agent loop needs, and the graph model doesn't depend on how
precise the frontend is.

### Simpler or narrower approach

A linter rule per property (clippy lints, a `deny.toml`) handles each
property alone, but every new property is a new lint, written in Rust,
in someone else's tool. Rules as queries are a file.

### Other alternatives considered

- **rust-analyzer's SCIP index as the first frontend.** Precise, but the
  index is of the whole workspace, so no part of it can be cached by a
  file's content, and every change re-runs rust-analyzer (seconds on a
  small workspace). It is the natural second frontend.
- **rust-analyzer as a library.** Precise and incremental, but a large,
  fast-moving dependency to build before the model is proven.
- **RDF and SPARQL, or Soufflé.** Mature, but a second runtime to ship,
  and triples make every fact with more than two parts a set of facts.

### Do nothing

Agents keep adding the twentieth way to read an environment variable,
and reviewers keep catching some of them.

## Prior art

- **CodeQL and Glean**: extract facts into a database and query them with
  a Datalog. anvil keeps the model and leaves out the database.
- **John Lakos, _Large-Scale C++ Software Design_**: levelization; a
  component graph without cycles is what makes a system testable and
  understandable in parts. anvil checks it at every level of nesting.
- **dependency-cruiser, import-linter, ArchUnit**: per-language
  dependency rules; their layering rules are anvil rules.
- **oxc_cache**: the cache's mechanisms.
- **xvp**: the daemon a CLI finds or starts, kept warm across checks; the
  model for `anvil server` (below).

## Unresolved questions

### During implementation

- The exact output of `anvil facts` (Datalog text, or TSV per relation).

### Out of scope

- Retention for the cache: summaries accumulate until `anvil cache gc`
  exists.
- Baselines: accepting existing violations in a project that adopts a
  rule late. `pi-anvil` only reports what a run introduced.

## Future possibilities

- **`anvil server`**: a daemon, found or started by `anvil check` as
  `xvp` finds `xvpd`. Done as [RFD0002](RFD0002-anvil-server.md), keeping
  reports warm rather than graphs: an unchanged project is answered by
  looking at its inputs again, a changed one is checked as soon as the
  change settles.
- Recursive rules in datafox, so a project can define its own derived
  relations.
- A precise Rust frontend, and frontends for other languages.
- Checks between two revisions: "this module's interface didn't change,
  and its insides shrank".
