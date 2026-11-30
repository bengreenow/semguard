# RFD0019 - A turn costs what it changed

- Feature Name: `a_turn_costs_what_changed`
- Status: Accepted (by `leostera`, 2026-11-29, "go for it! let's make anvil the fastest most flexible checker in the planet")
- Author: `leostera`
- Start Date: `2026-11-29`
- Updated: `2026-11-30`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

An agent edits one file and asks `anvil check --format json` again. That
turn's cost should be what the edit changed, not the size of the project.
This RFD records where a turn's time went, and five changes that move it
toward that:

1. A file's rules run at once, as files already do.
2. anvil compiles and matches `sites.scm` itself, in one walk of the tree,
   instead of with tree-sitter's `Query`, which costs 36–90 ms to compile
   for Swift and C#.
3. The server sends a report serialized once, through large socket
   buffers. The client reads it straight into a report and prints it
   without building a JSON value first.
4. The server keeps in memory what its checks read from the cache. A
   check after an edit reads from disk only what the edit changed.
5. `bench/turns.py` measures two builds alternately, on a project per
   language.

Every project finds the same violations as before. What's left, in the
order it pays, is under [What's next](#whats-next).

## Motivation

The rule-driven-extraction spike (`docs/spikes/rule-driven-extraction.md`
on `spike/rule-driven-extraction`) found that rules are 3–16 ms of a
13–100 ms server turn, and read about 95% of the facts a pack's frontend
extracts. So choosing what to extract by the rules would save little. The
inversion that pays is the edit's: a turn should do the work its edit
asks for.

Measured on mac_studio at `b35eff8`, a turn was mostly everything else:

- **The client.** A reused report of zod's 6,189 violations took 63 ms of
  wall time, against 4 ms in the server. The server cloned the report,
  converted it to a `serde_json::Value` and serialized that. The client
  parsed the line into a `Value`, converted that into a report, built
  another `Value` to print, and printed it through stdout's 1 KiB line
  buffer. A 2 MB report also crossed a Unix socket whose buffers are
  8 KiB on macOS.
- **Reading the cache.** Each check reopened, checksummed and decoded
  every file's cached summary: 50 ms of Polly's 88 ms turn, for its 803
  files, all spent in `open`, `read` and blake3.
- **Compiling queries.** tree-sitter's query compiler analyses every
  pattern against the grammar's parse tables: 36–45 ms for Swift's
  `sites.scm` and 53–73 ms for C#'s on mac_studio. Every process that
  reads one of their files pays it.
- **A file's rules ran one after another.** The edited file waited for
  the sum of its rules, not the slowest.

## How it's measured

`bench/turns.py` runs two builds of anvil alternately, in ABBA order, on
one project per language:

| Language | Project | Edited file |
| --- | --- | --- |
| Swift | Alamofire | `Source/Core/Session.swift` |
| C# | Polly | `src/Polly.Core/ResiliencePipelineBuilderBase.cs` |
| Rust | ripgrep | `crates/core/flags/defs.rs` |
| TypeScript | zod | `packages/zod/src/v4/core/schemas.ts` |
| Go | fzf | `src/terminal.go` |
| Java | Gson | `gson/src/main/java/com/google/gson/Gson.java` |
| Python | httpx | `httpx/_client.py` |

Each build reads its own APFS clone of the project, with its own
`ANVIL_HOME` and server. For each project it records:

- **violations**: whether both builds find the same ones, checked cold in
  their own process;
- **cold**: `check --no-cache` in its own process, every file parsed;
- **edit**: one line appended, then asked at once through the warm
  server. The request checks.
- **reused**: nothing changed, so the server answers with the report it
  kept;
- the server's resident memory.

Each sample is the wall time of the `anvil check --format json` process,
as pi-anvil runs it. The numbers below are medians of 9 on mac_studio.
Every sample and its provenance are in `bench/results/`.

## The changes

### A file's rules at once

`FileChecks::check` evaluates a file's rules with rayon over a shared,
read-only store. Before, it ran them in a loop. Files were already checked
at once, so this only matters when few files changed: the edited file of a
turn. The answers and their order don't change; each rule's timing is
still its own.

### `sites.scm`, compiled by anvil

A construct query only constrains the shape of the tree (RFD0018), so it
needs none of tree-sitter's analysis. `anvil_lang::patterns` compiles a
`sites.scm` itself and matches it in one walk of the tree. It supports:

- `(kind ...)`, including a supertype's kinds;
- `"anonymous"` nodes;
- `(_)` (any named node but a parse error) and `_`;
- alternations of kinds;
- `field:` and `!field`;
- `.` anchors, where comments don't count;
- `@captures`.

Predicates (already refused by RFD0018), quantifiers and alternations of
more than kinds don't compile. A pattern with a fielded child first asks
the node for a child in that field, which is cheap, before it reads all
the node's children. That is what `(_ type: (identifier))` needs at every
node in C#. Lists of children are reused, not allocated.

A construct's parts are now in the order they're written, then by role,
whichever engine found them. Its nesting is ordered by start, then by the
longest, then by kind. So the Swift, C#, Go and Java summaries changed
version.

tree-sitter's `Query` stays the reference. `anvil_lang::oracle` runs both
on the same text and reports every construct they read differently. Each
grammar crate's tests run it over the pack's fixture and a file left
mid-edit. The example `sites_oracle_<lang>` runs it over any project.

On mac_studio, best of 3:

| | Constructs | Compile: `Query` | Compile: anvil | Match: `Query` | Match: anvil |
| --- | --- | --- | --- | --- | --- |
| Swift (Alamofire, 101 files) | 14,393 | 35.7 ms | 0.12 ms | 50.8 ms | 34.5 ms |
| C# (Polly, 803 files) | 40,286 | 53.3 ms | 0.24 ms | 136.5 ms | 123.6 ms |
| Go (fzf, 91 files) | 9,866 | 0.58 ms | 0.04 ms | 40.8 ms | 26.5 ms |
| Java (Gson, 270 files) | 8,031 | 2.77 ms | 0.10 ms | 55.9 ms | 36.2 ms |

The two engines agree on all 72,576 constructs.

`tags.scm` and `imports.scm`, which only Go and Java use, stay with
tree-sitter. They need alternations with captures, `?`, and tree-sitter's
order of matches, and they cost under 4 ms to compile.

### The report on the wire

- **Serialized once.** The server keeps the report serialized, as an
  `Arc<RawValue>`, from the check that made it. A reused answer copies
  those bytes. `Answered` is what the server writes; the client reads it
  as `Checked`, and a test holds the two to the same shape.
- **No `Value` in between.** A JSON-RPC response keeps its result as
  written (`RawValue`), so the client deserializes the report straight
  from the line.
- **Large buffers.** A connection asks the kernel for 4 MiB each way,
  where macOS's default is 8 KiB. Moving 2 MB between two processes took
  1.4 ms in about 256 handoffs; with a 1 MiB send buffer or more it takes
  0.1 ms.
- **Printed straight.** `--format json` serializes the report directly
  (`render/json.rs`) into one buffer and writes it whole. It no longer
  builds a `Value` and prints it a KiB at a time. The output is the same,
  byte for byte. The MCP server still gets a `Value`, built from the same
  serializer.

Together they take a reused answer of zod's report from 62.7 ms to
23.3 ms of wall time.

### Memory between checks

`anvil_cache::Memories` is what a process keeps of a project's caches
between checks. A `FileCache` opened `remembering` it reads through
memory first:

- a file's result, by the blob it's kept in, which is named by the
  digest of the file's content;
- a worktree's own results (`kept`), such as each file's answers.

What it reads from disk or computes, it keeps there. `anvil server` keeps
one `Memories` per project and gives it to every check of that project. A
check in its own process has none and reads the disk as before.

It holds what the disk holds, never anything else. A file's result is
valid for as long as its digest is. A worktree's `kept` results are
checked by their reader against the file digests and rule keys they were
computed from, as they are when read from disk. So a result the memory
has but another process changed on disk is stale only as a cache can be:
it costs work, never an answer. Whatever a check of a cache didn't use is
dropped when that check saves, so the memory holds one check's worth of
results.

Summaries are now `Arc<FileSummary>`, shared between the memory and the
check that reads them.

## Results

`b35eff8`, before these changes, against `9b196d0`, with all of them: the
wall time of `anvil check --format json`, median of 9 on mac_studio
(`bench/results/2026-11-30T05-18-34Z-memory-mac-studio.json`). Both
builds find the same violations on every project.

| Project | Violations | Cold | Edit turn | Reused turn | Server memory |
| --- | --- | --- | --- | --- | --- |
| Alamofire | 369 | 148.1 → 111.5 ms | 55.2 → 46.0 ms | 15.6 → 12.4 ms | 118 → 117 MiB |
| Polly | 1,682 | 298.3 → 234.1 ms | 103.0 → 57.8 ms | 26.2 → 14.8 ms | 218 → 166 MiB |
| ripgrep | 840 | 169.3 → 165.5 ms | 94.1 → 82.0 ms | 16.4 → 10.1 ms | 159 → 158 MiB |
| zod | 6,189 | 191.5 → 165.3 ms | 164.5 → 125.1 ms | 62.7 → 23.3 ms | 238 → 279 MiB |
| fzf | 150 | 145.2 → 134.8 ms | 118.4 → 107.0 ms | 9.7 → 8.7 ms | 111 → 114 MiB |
| Gson | 110 | 156.9 → 144.8 ms | 66.5 → 53.5 ms | 13.8 → 12.9 ms | 119 → 123 MiB |
| httpx | 123 | 51.5 → 47.8 ms | 28.7 → 24.7 ms | 11.6 → 10.6 ms | 120 → 116 MiB |

Swift and C# gain the most cold, mostly from compiling `sites.scm`. Polly
gains the most on an edit: its check after an edit went from 88 ms to
38 ms, and its `csharp.load` from 56.4 ms to 8.7 ms. zod gains the most
on a reused report.

A few edit samples were answered `reused`. Their server had already
started a check of the edit from its watcher, so the request waited for
that check and took its report. That report is fresh; the answer only says
the request didn't start the check.

## What's next

Measured on mac_studio after these changes, an edit turn is still mostly
the server's check. Its stages, median of 7:

| Project | Check | Biggest stages |
| --- | --- | --- |
| Alamofire | 31.5 ms | `swift.load` 17.1, `swift.files` 8.4, `swift.resolve` 4.3 |
| Polly | 38.2 ms | `csharp.resolve` 14.2, `csharp.load` 8.7, `csharp.files` 7.0 |
| ripgrep | 79.2 ms | `rust.load` 33.7, `rust.resolve` 13.9, `library` 6.0, `evaluate` 5.0 |
| zod | 96.9 ms | `ts.sync` 93.7 |
| fzf | 97.5 ms | `go.load` 75.4, `go.files` 15.9, `go.resolve` 3.4 |
| Gson | 39.7 ms | `java.resolve` 17.5, `java.files` 10.5, `java.load` 9.2 |
| httpx | 12.1 ms | `python.files` 4.5, `python.resolve` 3.6, `python.load` 2.9 |

What's left, in the order it pays:

- **Summarizing the edited file.** On fzf's 257 KB `terminal.go`, about
  a third is the parse. The rest is the `tags` query, the sites, the
  `imports` query and a walk for nesting and comments: four passes over
  one tree. Next:
  - keep each recently edited file's tree in the server and reparse
    incrementally (`Tree::edit`, then `Parser::parse` with the old tree).
    A one-line edit of `terminal.go` reparses in 0.25 ms, against 39 ms
    from scratch.
  - match `imports.scm` only where imports can be.
  - fold the walks into one.
- **Resolving names.** 14–18 ms on Polly, Gson and ripgrep resolves every
  name in every file. Resolving only what the changed declarations touch
  is next; Rust already replays its resolutions.
- **TypeScript's sync.** `ts.sync` is 94 ms of zod's edit turn, for one
  182 KB file. It needs its own look.
- **The layout walk.** A check lists every directory and stats every
  file to see what changed. The server's watcher could say instead,
  without trusting it for correctness.
- **Rules.** datafox's evaluation is being made as fast as the spike's
  `anvil-fast` in datafox itself, in its own session. anvil only bumps
  its pin.
- **Rules choosing what's extracted** comes last. The demand set's
  fingerprint would go into the cache key, and `anvil query` and MCP
  would still extract everything.

## Invariants

- **Same answers.** Both builds find the same violations on every
  project `turns.py` measures, and every pack's fixture is unchanged.
- **The matcher reads what tree-sitter reads.** The oracle tests compare
  every construct, its parts and its nesting.
- **Memory holds what the disk holds.** A file's result is keyed by its
  content's digest. `kept` results are validated by their readers. What a
  check didn't use is dropped.
- **One shape on the wire.** The server's `Answered` reads as the
  client's `Checked`, and a test holds them together.

## Alternatives

- **A JIT for rules.** Rules are a small part of a turn, and the spike's
  interpreter with slots and interned values (`anvil-fast`) comes within
  10× of hand-written Rust. If anything is compiled, it's the built-in
  packs, at build time.
- **Keep tree-sitter's `Query` for `sites.scm`.** It's the reference, but
  its compile costs every process that reads a Swift or C# file 36–90 ms,
  more than the rest of a small check.
- **A binary protocol.** Postcard can't encode a report as it is: its
  baseline's `Gone` is `#[serde(flatten)]`. JSON-RPC lines stay
  debuggable with `nc`. Sending a report serialized once, through large
  buffers, brought most of the win.
- **The server renders the output.** The client would only copy bytes to
  stdout. It would move `render` into the server's crate, and the
  `server` field of a report differs per answer. Printing straight from
  the report was enough for now.
