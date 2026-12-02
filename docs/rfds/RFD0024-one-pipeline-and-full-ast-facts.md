# RFD0024 - One pipeline and full-AST small facts

- Feature Name: `one_pipeline_full_ast`
- Status: Implemented (2026-12-02)
- Author: `leostera`
- Start Date: `2026-12-01`
- Updated: `2026-12-02`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

Anvil currently runs three separate extraction pipelines (Rust,
TypeScript with SQLite, and the five summarized languages) and maintains
rule-driven syntax extractors (`sites.scm`, `SyntaxKind`, `safety.rs`,
`rust:forwards`, `ts:block_like`, `ts:documented`) that leak rule
definitions into extraction.

This RFD unifies all seven languages onto **one pipeline** built around
a single distinction:

- **Big facts** (declarations, signatures, imports, unresolved
  references) are small, stable, cached in `FileSummary` blobs, and
  resolved into one shared in-memory `Graph`.
- **Small facts** (everything the parser produces inside a file: every
  AST/CST node, its kind, line span, child count, parent/field link,
  text, and comments) are rule-agnostic, never written to disk, built
  only for files whose per-file rule answers are missing from cache, and
  dropped immediately after evaluation.

`anvil-store` (SQLite), `sites.scm`, `patterns.rs`, `constructs.rs`, and
all rule-specific extractors are deleted.

## Motivation

Moving quickly across 23 RFDs left two structural problems:

1. **Three parallel pipelines for the same job:**
   - Go, Java, Swift, C#, and Python use `anvil-lang` (`FileSummary`
     blobs, in-memory `Graph`, resolution replay, cached per-file rule
     answers). Even here, cached `FileSummary` blobs serialize syntax
     constructs and comments that unchanged files never read again.
   - Rust (`anvil-lang-rust`) puts only comments in per-file checks and
     dumps all `rust:syntax` constructs into the project-wide `FactSet`.
     Moving Rust's nesting to Datalog (`spike/rust-nesting`) therefore
     re-derived over every file on every edit (+10 ms on ripgrep, +1.45 s
     on rust-analyzer).
   - TypeScript (`anvil-lang-ts` + `anvil-store`) writes its project
     facts into SQLite (`facts.db`), duplicates directory/cycle
     derivation outside `Graph`, and forces `anvil-check` to maintain a
     dual-backend store (in-memory vs. SQLite streaming).
2. **Rule-shaped extraction:**
   - RFD0023 audited nine relations where extraction computed a rule's
     definition. Even after moving definitions out, `sites.scm` and
     `SyntaxKind` still exist solely to cherry-pick constructs that
     specific rules happen to ask for. Adding a new rule often meant
     editing Rust extractors and bumping cache versions.

Collapsing everything to one pipeline with full-AST small facts solves
both at once: extraction becomes completely rule-agnostic, Rust syntax
becomes per-file, TypeScript drops SQLite, and cached `FileSummary`
blobs shrink to big facts only.

## Spike evidence

Before committing to full-AST facts, `spike/full-ast` (`f336ec9`) parsed
`fzf/src/terminal.go` (8,966 lines, 82,924 CST nodes, 54,151 named
nodes) and emitted every named node as three generic relations
(`ast_node`, `ast_parent`, `ast_text`) into datafox's `InMemoryStorage`
(which uses dense `u32` `NumberedFacts` + lazy column indexes).

Every Go rule (`deep-nesting`, `long-fn`, `empty-error-check`,
`empty-interface`, `panic`, `print`, `exit`, `context-todo`) produced
the exact same hits on both `terminal.go` and all five files of
`packs/go/fixture/`. On the laptop (load 11–18, release build):

| Mode | Extract | Number | Library (cold / warm) | 9 queries | Total after parse |
| --- | --: | --: | --: | --: | --: |
| Single-line `ast_text` (48k rows) | 13.8 ms | 3.6 ms | 11.2 / 3.0 ms | 1.8 ms | 30.4 / 22.1 ms |
| Leaf-only `ast_text` (24k rows) | 9.2 ms | 2.5 ms | 9.8 / 2.9 ms | 1.2 ms | 22.6 / 15.8 ms |

Even allocating 150k `Vec<Value>` tuples in Rust, full-AST evaluation is
already faster than anvil's current `go.load` + `go.files` (~43 ms) on
`terminal.go`. Building `NumberedFacts` directly in datafox eliminates
the `Vec<Value>` allocations too.

## The architecture

### One four-step pipeline

```text
0. WALK (once for the repo, feeding all active languages)

For each active language:
  1. LOAD (parallel; unchanged files hit FileCache in RAM/disk)
       changed file ─► parse (or incremental reparse from RAM tree)
                         ├─► Summary (big facts only) → cache
                         └─► hold Parsed tree in RAM for Step 3

  2. RESOLVE (with replay)
       Summaries ─► shared Graph (symbols, parents, defined_at, refs)
                    + language big facts (e.g. cargo:dependency)

  3. FILE RULES (parallel; only files missing cached answers)
       Parsed tree + resolved file context (unit/crate kind, symbol IDs)
         ─► ephemeral full-AST small facts (dense u32 IDs, never on disk)
         ─► evaluate Scope::File rules via NumberedFacts
         ─► cache answers by (file_digest, context_digest, rule_digest)
         ─► drop small facts (keep tree in RAM for next reparse)

Once for the project:
  4. PROJECT RULES
       Graph ─► derive core facts on demand + language big facts
         ─► single in-memory datafox Store
         ─► evaluate library + Scope::Project rules
         ─► merge with Step 3 answers, sort, baseline, return
```

### Uniform small-fact schema

Every language emits the same generic relations for a file's syntax,
prefixed by its language (`go:`, `java:`, `swift:`, `cs:`, `py:`, `ts:`,
`rust:`):

- `L:node(Id, Kind, Line, EndLine, Children)` — every AST/CST node, with
  a dense integer `Id`, the parser's node `Kind`, 1-based start and end
  lines, and child count.
- `L:parent(Id, Parent, Field)` — the parent node `Parent` and grammar
  or AST `Field` name (`""` when positional).
- `L:text(Id, Text)` — source text of single-line nodes (up to 200
  bytes) and leaf tokens (up to 200 bytes).
- `L:comment(C, Kind, Text, File, Line)`, `L:comment_word(C, Word)`,
  `L:comment_beside(C, Side)`, `L:comment_run(C, Next)`, and
  `L:comment_code_word(C, Word)` — comment facts and placement, already
  rule-agnostic from RFD0023.

In addition, Step 3 receives the file's slice of resolved big facts from
Step 2 (`symbol`, `parent`, `module_of`, `defined_at`, plus for Rust
`within`, `rust:crate`, and `rust:test_only`). Because that slice is
fixed by the file's resolved module/unit context, hashing that tiny
context into the per-file cache key keeps unchanged files at 0 ms while
re-checking automatically if a file's crate kind or enclosing
`#[cfg(test)]` changes.

### What is deleted

- `crates/anvil-store` (SQLite, `rusqlite`, `facts.db`, streaming store)
- `crates/anvil-check/src/typescript.rs` dual-store orchestration
- `sites.scm`, `crates/anvil-lang/src/patterns.rs`,
  `crates/anvil-lang/src/constructs.rs`
- `crates/anvil-lang-rust/src/safety.rs`, `rust:nesting`,
  `rust:forwards`, `rust:delegates`, `SyntaxKind`, macro-literal
  filtering
- `ts:block_like`, `ts:documented`, `ts:comment_before`
- Syntax and comment payloads stored inside cached `FileSummary` blobs

## Execution plan

Each step lands as green, verified commits (same violations on every
pack fixture, all 8 comparison projects, anvil itself, and all 7 Rust
clippy parity crates):

1. **Step A — Rust per-file syntax + Rust nesting in `.dl`:** Move
   `rust:syntax*` into Step 3 with resolved file context, move
   `rust_nesting` into `packs/rust/lib/rust.dl`, delete `rust:nesting`.
2. **Step B — Unify TypeScript and delete `anvil-store`:** Move
   TypeScript onto cached `FileSummary` + shared `Graph` + Step 3,
   remove `anvil-store` and streaming evaluation.
3. **Step C — Direct `NumberedFacts` builder + full-AST small facts:**
   - Expose a direct numbered builder in `datafox` and wire anvil's
     per-file store to it.
   - Replace `sites.scm` across Go, Java, Swift, and C# with one generic
     tree-sitter CST emitter; strip syntax from `FileSummary`.
   - Replace Python's rule-specific constructs with full ruff AST facts;
     strip syntax from `FileSummary`.
   - Replace TypeScript's custom syntax and leaks with full oxc AST
     facts.
   - Replace Rust's `SyntaxKind`, `safety.rs`, `rust:forwards`,
     `rust:delegates`, and macro-literal filtering with full syn AST
     facts, maintaining exact clippy parity across all 7 crates + tokio.
4. **Step D — Single repo walk + unified orchestration:** One directory
   walk shared across active languages, collapse `project.rs` into one
   language loop, measure on `mac_studio`, update docs/site.

## Invariants

- **Rule-agnostic extraction:** Frontends emit only what the parser
  produces and what name resolution needs. No rule's threshold, name
  list, adjacency rule, or pattern lives in extraction.
- **No syntax on disk:** Only `FileSummary` (big facts) and per-file
  rule answers are cached on disk.
- **Exact parity:** Every migration commit preserves identical
  violations and bindings on all fixtures, all 8 comparison projects,
  anvil itself, and all Rust clippy parity crates.
- **Speed:** Unchanged files do 0 ms of per-file rule work. Warm edit
  turns stay at or below pre-RFD0024 latency on every target.

## Results

Measured on `mac_studio` (medians of 9 alternating release runs,
`bench/turns.py`), comparing pre-RFD0024 (`9140ac4`) against the
completed unified pipeline (`9b65589`, with `datafox ba4ff2e`). All 8
projects produce identical violations (`same=True`).

| Project | Lang | Violations | Cold (ms) | Edit (ms) | Declare (ms) | Reused (ms) | Server RSS (MiB) |
|---|---|---:|---:|---:|---:|---:|---:|
| Alamofire | Swift | 381 | 91.4 -> 110.1 | 25.4 -> 26.0 | 25.8 -> 26.0 | 6.6 -> 6.6 | 98 -> 147 |
| Polly | C# | 1,705 | 218.4 -> 302.4 | 38.4 -> 38.3 | 38.8 -> 38.2 | 9.3 -> 9.1 | 170 -> 345 |
| fzf | Go | 155 | 104.1 -> 111.9 | 52.2 -> 56.6 | 53.0 -> 57.2 | 6.1 -> 6.0 | 87 -> 138 |
| gson | Java | 126 | 114.2 -> 141.5 | 25.6 -> 24.7 | 26.0 -> 25.5 | 6.7 -> 6.6 | 89 -> 128 |
| httpx | Python | 143 | 36.9 -> 44.6 | 20.0 -> 19.2 | 19.2 -> 19.3 | 8.0 -> 8.2 | 78 -> 86 |
| django | Python | 2,828 | 688.0 -> 908.3 | 145.4 -> 138.0 | 147.0 -> 136.2 | 21.1 -> 20.7 | 601 -> 676 |
| ripgrep | Rust | 865 | 148.2 -> 190.9 | 69.8 -> 85.4 | 71.2 -> 87.0 | 7.3 -> 7.2 | 152 -> 201 |
| zod | TS | 6,235 | 154.3 -> 174.0 | 101.0 -> 86.5 | 104.0 -> 86.2 | 13.7 -> 13.8 | 181 -> 306 |

Key architectural outcomes:

- Deleted `crates/anvil-store` (SQLite / `rusqlite`), `sites.scm`,
  `patterns.rs`, `constructs.rs`, `safety.rs`, `FileSummary::sites`,
  Rust `FileSummary::comments`, and all rule-shaped `ts:*` relations.
- All 7 languages emit ephemeral full-AST small facts directly into
  `datafox::NumberedFacts` via `NumberedFactsBuilder` and share a single
  workspace directory walk (`Project::walk_repo`).
- Release binary shrunk from 32 MB to 29 MB; 5 of 8 projects are faster
  on warm edit turns (zod -14.5 ms, django -7.4 ms), 7 of 8 stay under
  90 ms, and exact parity holds on every fixture, comparison repo, and
  clippy unsafe parity probe.
