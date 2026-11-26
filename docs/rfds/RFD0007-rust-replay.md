# RFD0007 - Resolving only the Rust that changed

- Feature Name: `rust_replay`
- Status: Accepted (by `leostera`, 2026-11-26, "lets fix the rust support here")
- Author: `leostera`
- Start Date: `2026-11-26`
- Updated: `2026-11-26`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

A warm Rust check used to parse nothing and still resolve every path of
every file again. On zed (2,023 module files, 1.6 million references),
that was 0.8 s of a 1.5 s check after a one-line edit. Now each file's
resolved references are kept under a key made of everything resolving
them reads. A run replays every file whose key holds and resolves the
rest. After a body edit in zed's largest file, the resolve stage takes
464 ms instead of 1,063 ms, and the check takes 0.95 s instead of
1.53 s. What a check finds doesn't change.

## Motivation

An agent's hook runs a check after every turn, so the time that counts
is the time after a one-file edit. TypeScript checks are per file
(RFD0005) and take 0.04–0.4 s on the projects whose rules we ran. Rust
checks took 0.35–2.1 s, and a profile of zed's showed where:

| stage, zed, one body edit | before |
| --- | --- |
| load summaries (all cache hits) | 160 ms |
| items and impls into symbols | 65 ms |
| paths, `use`s, method calls into references | 783 ms |
| `rust:*` facts | 120 ms |
| derive and evaluate | 190 ms |

Resolution reads what every crate declares, so one file's references
can't be derived from that file alone. They do stay the same unless
something they could resolve through has changed.

## Goals

- A check that replays finds exactly what resolving everything finds.
- After a body edit, only the edited file is resolved again.
- Moving an item (adding a line above it) resolves only its file again.
- No new fact, rule or flag.

## Non-goals

- Keeping the graph between runs. The symbols are still built every run
  (about 70 ms on zed), since every key reads their ids.
- Making comment rules per file for Rust (RFD0005 style).

## Reference-level explanation

`resolve(tree, previous, wanted)` builds the symbols as before, then
walks the instances (a module file in its place in a crate's module
tree). For each it computes a key from:

- `resolve::VERSION` and `summary::VERSION`;
- the workspace's crates, with their ids and externs;
- the file's name, its module's id, and its content's digest;
- for every crate the instance's crate can reach, what each of its files
  declares: its name, its module's id, and its *interface*.

A file's interface is the digest of its items and `use`s with their
lines set to zero, plus its parse error. It's computed when the file is
parsed and kept in its `FileSummary`, so a warm run doesn't serialize
every summary again. No symbol's id is made of a line, and where an item
is written reaches only its own file's facts (`defined_at`, its own
references' sites). So a line inserted above an item leaves every other
file's key alone.

An `Entry` records what resolving an instance added: its references and
its `rust:unresolved` rows, with symbols named by id (or by path, for
an external one), so it means the same in another run's graph. If every
project symbol the entry names exists, replaying it adds the same
references and rows. Otherwise the instance is resolved again. The rows
are the same either way because both paths go through
`Builder::reference` and `Builder::unresolved`.

`rust:method_call` facts are written, not resolved, so they come from
the summary on both paths. The method candidates (functions by name,
test-only symbols, reachable crates) are built only if some instance is
resolved.

The entries are kept in the file cache as one blob per worktree
(`trees/<worktree>.resolutions`, via `FileCache::{kept, keep}`). It is
rewritten only when the set of keys changed. On zed it is 27 MB, which
takes 58 ms to read and 53 ms to write.

## As built

Measured on zed at `/tmp/agent-targets/zed` with its own rules. The
baseline is `034cd75`. Each figure is the median of 7 runs, alternating
the two binaries. The load average was 11–14, so the figures are rough.
Each edit run toggles a `let` in the first function of
`crates/editor/src/editor.rs` (13,434 lines).

| run | `rust.resolve` before | after | wall before | after |
| --- | --- | --- | --- | --- |
| warm, nothing changed | 1,047 ms | 388 ms | 1.55 s | 0.94 s |
| one body edit | 1,063 ms | 464 ms | 1.53 s | 0.95 s |

After the edit, the resolve stage splits into symbols 69 ms, references
135 ms (112 ms of it replay), facts 136 ms, and the blob's read and
write about 110 ms.

Violations are the same: 2,358 either way, the same rows after the edit
is reverted, and after the edit the only differences are rows in
`editor.rs` that moved down a line.

`crates/anvil-rust/tests/reuse.rs` covers the invariant. It analyzes a
three-crate workspace with the cache and without it after each of these
edits and asserts the facts are equal:

- a body edit;
- a moved item;
- a new method that a crate can reach;
- a function removed while a path still names it.

It also asserts how many files each run replayed.

## Drawbacks

- The keys are coarse: a crate's new item resolves again every crate
  that can reach it (684 of zed's 2,023 files for `editor`), even those
  that never name it. Method calls make that necessary unless method
  resolution moves out of the key.
- 27 MB more cache per worktree for a project of zed's size.
- The interface lives in the summary, so changing what it covers needs a
  `summary::VERSION` bump. A stale interface replays stale references.
  During development, a build that changed the interface without
  bumping the version re-resolved 684 files after a body edit.

## Rationale and alternatives

- **Keep the whole graph between runs and patch it.** That would make
  the symbols incremental too, but `SymbolIx`s, `Arc` file names and
  the facts would have to survive across processes. Ids already do.
- **Key on what each path resolved through.** That would be finer than
  the reachable crates, but it needs a dependency trace in
  `lookup_in`, its memo and its glob walks, and a missed dependency
  would give a wrong result rather than a slow one.
- **Run Rust rules per file, as TypeScript's are.** That helps the
  syntax and comment rules but not graph rules, which are most of the
  Rust rules people write.

## Unresolved questions

- Should `anvil server` keep the entries in memory? It reads the blob
  each check today.

## Future possibilities

- The rest of the after-edit time on zed: load (150 ms), the `rust:*`
  facts (135 ms), derive (170 ms), and the blob (110 ms). The facts
  could be replayed per file the same way.
- Per-file Rust syntax and comment rules (RFD0005 for Rust).
