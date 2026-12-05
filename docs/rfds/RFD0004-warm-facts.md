# RFD0004 - Warm facts: a fact database, streamed rules, TypeScript, and agent plugins

- Feature Name: `warm_facts`
- Status: Accepted (by `leostera`, 2026-11-25, "the anvil server would update the ones as files change, so the server keeps the facts/graph warm")
- Author: `leostera`
- Start Date: `2026-11-25`
- Updated: `2026-11-25`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil builds every fact of a project in memory for every check, and
datafox evaluates rules over that. It holds for rust-analyzer (1.1M
facts) and not for a project like Cloudflare's dashboard (30,059
TypeScript files, 5.2M lines: about 10M facts at rust-analyzer's 1.85
per line). This RFD:

1. keeps facts in a SQLite database per project, each fact under the
   file it came from;
2. has `anvil server` keep it warm: when a file changes, only that
   file's facts are replaced;
3. evaluates rules with datafox reading the database as a stream of
   tuples, asked for by bound values, so nothing loads every fact;
4. adds TypeScript and JavaScript, extracted per file with oxc
   (`oxc_parser`, `oxc_semantic`, `oxc_resolver`), and oxlint's findings
   as facts;
5. adds plugins that keep Claude Code, Codex and OpenCode inside a
   project's rules, as pi-anvil does for Pi.

## Motivation

A rule is cheap; the facts under it aren't. Today a check reloads every
file's summary from the cache, resolves the whole project, derives every
relation and indexes them in memory: 280 ms on rust-analyzer when
nothing changed. That is linear in the project, every check, and the
memory it needs is too.

Most of that work redoes what didn't change. A file's facts depend on
the file (and, in TypeScript, on what its imports resolve to); an edit
changes one file's facts. The server already watches each project and
knows which files changed.

The second motivation is TypeScript: most of the code agents write is
TypeScript, and the projects to test against (`ai-agents/artifacts`, 582
files; `fe/stratus`, 30,059 files) are TypeScript.

## Goals

- A check's memory doesn't grow with the number of facts: rules read
  the database through indexes; only what rules derive is in memory.
- An edit to one file costs that file's extraction and its rows, not the
  project's: milliseconds after the server sees it.
- TypeScript projects get the core relations (`symbol`, `parent`,
  `within`, `defined_at`, `ref`, `dep`, cycles), so rules written for
  Rust's shape (no cycles, chokepoints, layers) work unchanged.
- One plugin per agent, each a few lines over one `anvil` command.

## Non-goals

- Types for TypeScript. A reference is what the file says it is (an
  import, a declaration, a global); a method call on a value of unknown
  type is a method call by name, as in Rust.
- Moving Rust onto the database now. Rust's resolution is whole-crate;
  its facts stay in memory and are read beside the database's. It moves
  once TypeScript proves the design.
- Incremental rule evaluation. Rules are evaluated per check, over warm
  facts.

## Guide-level explanation

Nothing changes for a rule. A TypeScript project gets anvil's relations:

```prolog
% .anvil/rules/env-chokepoint.dl
% Only `src/config` reads the environment.
ref(From, To, _, File, Line), startsWith(To, "process.env"),
!within(From, "src/config")
```

A symbol is named by where it is: a directory (`src/config`), a file
(`src/config/index.ts`), a declaration in it
(`src/config/index.ts#load`), a member (`src/config/index.ts#Config.load`).
A name from a package is the package's (`react#useState`,
`node:fs#readFileSync`); an import that resolves to nothing is named as
written (`./missing#Thing`).

`anvil server` keeps each project's facts in
`~/.anvil/cache/<project>/facts.db`. When a file changes, the server
extracts it again and replaces its facts; a check then evaluates the
rules over the database. `anvil check` without a server (CI) does the
same from the database it finds, extracting only files whose contents
differ from what it recorded.

oxlint's findings are facts too:

```prolog
% No `any` in the domain.
ts:lint(File, Line, "typescript/no-explicit-any"), within(S, "src/domain"),
defined_at(S, File, _)
```

An agent is kept inside the rules by its plugin: when a turn ends, the
plugin runs `anvil hook <agent>`, which hands back the violations the
turn introduced, and the agent fixes them before it stops.

## Reference-level explanation

### Architecture and boundaries

```text
datafox            + programs over Storage: streamed, batched, pipelined
crates/
├── anvil-store    the fact database: sources, relations, Storage (new)
├── anvil-ts       TypeScript and JavaScript, per file, with oxc (new)
├── anvil-check    rules over Storage: the database beside Rust's facts
├── anvil-server   keeps each project's database warm
└── anvil          anvil hook <agent>
packages/
├── pi-anvil
├── claude-anvil   Claude Code plugin: hooks over anvil hook (new)
├── codex-anvil    Codex hooks (new)
└── opencode-anvil OpenCode plugin (new)
```

### Streaming programs (datafox)

datafox has a streaming `Storage` (`get_facts(FactRequest) ->
TupleStream`) that plain queries use. Programs use `FactStore`, which
lends `&FactTuple` and so needs every tuple in memory. This adds:

- `evaluate_streaming(program, &impl Storage, wanted)`: the same strata,
  semi-naive rounds and aggregates as `evaluate`, with base relations
  asked of the storage and derived ones (and their deltas) in memory.
- `LayeredStorage`: derived relations from memory, the rest from below.
- Pipelined evaluation: a clause's matches go on to the next clause in
  batches, so what a query holds is bounded by the batch, not by the
  first relation's size.
- Batched requests: the matches of a batch of bindings are asked for at
  once (`get_facts_many`), so a store answers them in one job instead of
  one round trip each.

### The fact database (anvil-store)

SQLite (WAL, `synchronous = NORMAL`), one file per project:

- `sources(id, path, digest, extractor)`: a file, and what its facts were
  extracted from. Facts that come from no one file (directories, lifted
  edges, cycles) belong to a derived source.
- One table per relation: `(source, c0, ..., cn)`, an index on `source`
  and on each column.
- Writing a file's facts is one transaction: delete its rows, insert the
  new ones, record its digest.
- Reading is a `Storage`: a request's bound values become a `WHERE`, its
  rows are sent down a bounded channel as SQLite steps through them, by
  a pool of read connections.

Measured with rust-analyzer's 1.1M facts (one table per relation, every
column indexed): inserting them took 0.70 s and indexing 1.41 s (261
MB); reading them all back 279 ms; an indexed lookup 5.3 µs; replacing
the 16,410 `ref` rows of its largest file 136 ms.

### TypeScript (anvil-ts)

Per file, in parallel: `oxc_parser` parses, `oxc_semantic` resolves names
within the file, `oxc_resolver` resolves each import to a file (with the
project's `tsconfig.json` paths) or a package. A file's facts are
complete without any other file's:

- `symbol`, `parent`, `defined_at` for the file and its declarations
  (functions, classes and their members, interfaces, type aliases, enums,
  top-level variables);
- `ref` for references resolved in the file, to packages or globals;
- `ts:import(File, Local, Target, Name, Line)`, `ts:export(File, Name, S)` and
  `ts:reexport(File, Name, Target, Imported)`, and `ts:import_ref(From,
  File, Local, Kind, Line)` for a reference to an imported name;
- `ts:method_call(From, Name, File, Line)`, `ts:lint(File, Line, Rule)`.

A reference to an imported name becomes a `ref` by a join in anvil's
built-in library: the import's target file, its export of that name, and
re-exports, recursively. Directories, `within`, `dep`, cycles and
`fan_in` are derived after each batch of files is written.

### Keeping it warm (anvil-server)

The server already watches each project. It now applies a settled batch
of changes to the database (extract the changed files, replace their
facts, derive the derived source again) before it checks again.
Starting, it reconciles: a file whose `stat` and digest match its
source is kept.

### Agent plugins

`anvil hook <agent>` reads the hook's JSON from stdin and answers in the
agent's protocol. At a turn's start it records the project's violations;
at its end it checks again and, if the turn introduced a violation of a
rule that denies, asks the agent to continue with those violations and
why each rule exists. Each plugin wires its agent's hooks to it.

A turn belongs to the agent, not the checker. An installed plugin must
be silent without project opt-in. A check gets a short deadline; if it
fails, times out, or is canceled, the agent can finish. One user prompt
allows at most one request to correct new errors. A turn can finish even
when the agent does not fix them. Warnings and unchanged errors cannot
request a correction. This supersedes the three-attempt policy below.
Explicit CLI and CI checks still report findings and fail normally.

### Lifecycle and failure semantics

- A file that doesn't parse keeps no facts but `ts:parse_error`.
- A database that can't be opened, or was written by another version,
  is rebuilt.
- A batch of changes is one transaction: a check sees the facts before
  it or after it.

### Invariants

- A check over the warm database answers what a check of the same files
  from nothing would.
- Every row belongs to one source; replacing a source leaves no row of
  its old facts.

### Rollout and validation

- datafox: every program test passes over `Storage` too, with the same
  answers.
- anvil-store: replacing a source; a request streams what matches.
- anvil-ts: fixture tests per fact; a check of `ai-agents/artifacts`.
- Scale: `fe/stratus` cold, warm with one file edited, and the server's
  memory, against today's in-memory design where it can run.

### As built

Built as above, except where this says otherwise.

- **oxlint, removed (2026-11-26).** anvil embedded oxlint and made its
  findings `ts:lint(File, Line, Rule)` facts. No rule used them: not
  anvil's own rules, not the anti-slop pack, and none of the 456 code
  rules found in 62 projects' agent instructions needed oxlint (the
  survey behind RFD0005's follow-up). Embedding it pinned every oxc
  crate to oxlint's unpublished git tag and was one of the heaviest
  crates to build, for what running oxlint itself already gives. Rules
  about how code is written read the syntax facts (RFD0005) instead.

- **datafox.** `evaluate_streaming` and `LayeredStorage` as proposed;
  a clause's matches go on in batches of 256, and a batch's lookups are
  one `get_facts_many`. A `Storage` can estimate how many rows a pattern
  matches (`estimate_matches`), and a streamed query is planned with
  it. A lookup asked again in one evaluation is answered from what it
  kept (small answers, 2^16 tuples in all): a body probes once per
  binding before it, and most probes repeat. Every program test runs
  streamed too and must answer the same.
- **The database.** Strings are kept once, in `strings(id, text)`, and a
  relation's string columns hold their ids: `within`'s first column
  averaged 97 bytes, repeated in every row and index. `relations` keeps
  each relation's column types. Indexes are `source`, the first two
  columns together, and each other column; a relation created in a write
  is indexed once its rows are in. After each write, statistics are
  sampled for the tables written (`sqlite_stat1` only: with
  `sqlite_stat4`, SQLite planned every statement again on each bind, 60%
  of a lookup), and the log is checkpointed and truncated. Row counts for
  planning come from `max(rowid)`. A batch of lookups is one read
  transaction: SQLite looks at the file as each read starts. `sources`
  has no `extractor` column: the schema's version rebuilds the database
  instead.
- **TypeScript.** Symbols are named with `#` (above). Directories and
  cycles are derived sources (`:directories`, `:cycles`): directories
  again only when files come or go, cycles only when a file's `dep` rows
  changed. A file whose `stat` still holds isn't read; one with the same
  digest is only stamped again; when files come or go or a configuration
  changes, files whose imports now resolve elsewhere are extracted again.
  A `.js` specifier that names a `.d.ts` resolves to it. Not built yet:
  `ts:import_ref` and the library join that makes cross-file references
  `ref`s (a file's `ref`s are what it resolves itself), and `fan_in`.
  Without a cache (`--no-cache`), TypeScript's facts are extracted into
  memory.
- **oxlint.** `oxc_linter` isn't published, so it and every oxc crate
  come from oxc's repository at the tag of the crates.io release
  (`crates_v0.160.0`, a `[patch.crates-io]`). `ts:lint(File, Line, Rule)`
  is found only when a running rule reads it, and then for every file, as
  it's extracted: one parse, with oxlint's parse options always, so the
  other facts don't depend on linting. The rules are those the project's
  root `.oxlintrc.json` turns on (oxlint's correctness rules without one)
  and those a rule or the library names (`"typescript/no-explicit-any"`),
  which must be oxlint's: a name it doesn't have is an error when rules
  load, with the closest. What the files were linted with (oxc's release,
  the rules named, the configuration's text) is kept in `meta`; another
  lints every file again. A file with a parse error isn't linted, as
  oxlint doesn't lint one. Not read: nested `.oxlintrc.json` files, and
  JavaScript or TypeScript configurations (`oxlint.config.mts`), which
  oxlint loads with node. On stratus with oxlint's defaults, `ts:lint`
  is what oxlint 1.94.0 finds, (file, line, rule) for (file, line, rule):
  2,718 in both, and 3 more from oxlint in hidden directories anvil
  doesn't walk. A cold check took 17.0 s with it, 17.7 s without.
- **The server** syncs the database on each check, which is what keeps
  it warm: an unchanged file costs a `stat`. It doesn't yet apply the
  watcher's batch without walking the tree (0.3 s of a check on
  stratus). Reusing a report looks at every input again, in parallel.
- **Agent plugins.** `anvil hook <agent>` answers `UserPromptSubmit`
  and `Stop` in Claude Code's protocol, which Codex shares; a turn is
  kept in `~/.anvil/hooks/<agent>/<session>.json`. It never exits 2,
  which blocks in that protocol. Claude Code's and Codex's plugins are
  the same two hooks in `hooks/hooks.json` (Codex didn't run hooks
  written inline in its `plugin.json`), with marketplaces at the
  repository's root (`.claude-plugin/`, `.agents/plugins/`).
  opencode's plugin needs opencode 2.3, whose `experimental.idle` hook
  runs before a session goes idle; a `prompt` hook starts the turn. Each
  was run against its agent on a project whose rule forbids import
  cycles: asked for a change that makes one, each agent was sent back
  once, broke the cycle, and stopped.

Measured on this Mac (M4 Pro, SentinelOne inspecting every `open`),
`anvil check`, release build. "First build" and the hand-run rows are
single runs; the rest are medians of five from `bench/run.ts`
(`bench/results/2026-11-25T09-51-48-875Z-ts.json`, with
`2026-11-25T09-39-43-764Z-ts-artifacts.json` before lookups were
kept), with the rules in `bench/rules-ts`:

| Project | Check | First build | As built |
| --- | --- | --- | --- |
| artifacts (558 files, 236k facts) | cold | 1.56 s | 0.56 s |
| artifacts | warm | 0.51 s | 0.16 s |
| artifacts | one file edited | | 0.17 s |
| artifacts | without a cache (`--no-cache`) | | 0.17 s |
| stratus (30,064 files, 6.0M facts) | cold | 87.2 s, 1.17 GB RSS | 16.9 s, 1.19 GB RSS |
| stratus | warm | | 0.41 s, 129 MB RSS |
| stratus | one file edited, same imports | 1.18 s | 0.49 s |
| stratus | one file edited, a new import (by hand) | | 0.86 s |
| stratus | a file added (by hand) | | 1.00 s |
| stratus | a new worktree (no stat index) | | 5.8 s |
| stratus | without a cache (`--no-cache`) | | 5.8 s, 1.73 GB RSS |
| stratus | database on disk | 3.04 GB + 3.06 GB log | 0.51 GB |

Through `anvil server`, stratus unchanged is answered in 141 ms (it
looks at its 36k inputs again), and asked once the server has checked
an edit itself, 188 ms; the server holds 620 MB. Of a cold check,
reading the files is 4.5 s (the walk and `open`s), writing 4.6 s, and
building the indexes 4.9 s. A new worktree reads every file to digest
it, as there's no stat index for its path. Before lookups were kept,
artifacts' `apps-stay-apart` asked SQLite 290k lookups (184k of them
`parent(Dir, "apps")` for a few thousand directories) and a warm check
took 0.57 s, slower than one without a cache; it now asks 32k.

## Drawbacks

- SQLite reads cost more than memory: 2 to 5 µs a lookup against well
  under one. Batching, keeping what an evaluation asked, and the
  server's warm cache are what make it pay.
- A second evaluation path in datafox until the in-memory one is
  expressed over `Storage`.

## Rationale and alternatives

### Proposed design

The server already knows what changed; making facts live where the
server can update them per file is the smallest change that makes a
check cost what changed.

### Other alternatives considered

- Compiling rules to SQL and letting SQLite join. Faster joins, but a
  second semantics for negation, aggregates and recursion beside
  datafox's. Kept as a way to make batched requests faster if needed.
- Facts in memory in the server, updated per file. Warm, but memory
  still grows with the project, and a restart rebuilds everything.
- DuckDB: faster scans and bulk inserts, slower point lookups, and a
  large C++ dependency.

## Prior art

- Glean (Meta): facts about code in a database, updated incrementally,
  queried with Angle.
- CodeQL: a database of a program's facts, queried with Datalog (QL).
- rust-analyzer's salsa: recompute what a change invalidates.

## Unresolved questions

- Which columns need indexes: each is 0.1 to 0.6 s of stratus's cold
  build (the line columns among the dearest), and which a rule binds
  depends on its join order.
- Whether `within` is stored or computed from the symbol's name, which
  says where it is.

## Future possibilities

- Rust onto the database, per file.
- Incremental rule evaluation over the database's changes.
