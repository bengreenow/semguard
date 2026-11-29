# Spike: let the rules drive extraction

**Question.** Code changes on every agent turn; rules rarely change. Should the
rules (compiled ahead of time, or by a JIT) decide what gets extracted, so that each
turn does less work?

**Answer.** Partly. Extracting less, as the rules demand, saves little: with a whole
pack on, the rules read almost every relation. A turn's time goes to three other
places:

1. compiling the tree-sitter queries, once per process;
2. running a file's rules one after another;
3. datafox's cost per tuple, which is 80 times what compiled code costs.

The first two are cheap to fix. The third is where a JIT pays.

All numbers are from this (noisy) laptop, on release builds. The test case is
Alamofire, with an edit to its 85 KB `Source/Core/Session.swift`.

## Where a turn goes

| | CLI (`ANVIL_SERVER=off`) | server (agents' hooks) |
| --- | --- | --- |
| whole turn | 118–127 ms | 72 ms median of 7 |
| summarize the edited file | 72–95 ms | ~17 ms |
| of which compiling `sites.scm` | **~60 ms** | 0: compiled once per process |
| of which parsing / walking / matching | 10 / 5 / 1.4 ms | the same |
| that file's rules (`swift.files`) | 17–19 ms | 20–25 ms |
| other files' summaries, from the cache | 14–20 ms | |

Compiling each language's `sites.scm` with `Query::new`, best of 5:

| Go | Java | Swift | C# |
| --- | --- | --- | --- |
| 0.4 ms | 4.4 ms | 63 ms | 91 ms |

Swift's and C#'s grammars have very large parse tables, and tree-sitter analyses
every pattern against them. Matching all 9 Swift patterns on the file takes 1.4 ms;
walking its whole tree takes 0.6 ms.

## What the rules read

The file's 7,109 facts, set against what the Swift pack's rules read:

- **Never read:** `swift:import`, `module_of`, `swift:param(s)` and `swift:returns`,
  about 350 facts (5%).
- **`swift:comment_word`:** 4,364 facts (61%), read by one rule,
  `comment-restates-code`.
- **`call` constructs:** 199 of 258, read by one rule that only wants `Task` and
  `onAppear`. A constant pushed down into extraction would leave about 5.

At the level of whole relations, the demand set is nearly everything once a pack is
on. It shrinks only when rules are turned off, or when constants are pushed down.
Even then, the time saved is a slice of walk + match + facts, which together cost
about 8 ms for this file.

## What I changed on this branch

- **A file's rules run in parallel** (`files.rs`). A store is only read, and
  `answers` takes `&self`.
  - The edited file's rules drop from 17–19 ms to about 9 ms.
  - A turn through the server drops from 72 ms to 59 ms (medians of 7).
  - Every pack fixture and Alamofire, Polly and httpx find the same.
  - This is ready to land on `main` as it is.
- **Instrumentation**, behind `SPIKE=1`: `anvil-lang::load`, Swift's `summarize`
  and `syntax_files::check`.
- **Examples, spike-only:**
  - `anvil-lang-swift`: `query_cost` (each pattern's match and compile cost),
    `fact_demand` (facts by relation and kind) and `compiled_rule`.
  - `anvil-lang-{go,java,csharp}`: `compile_cost`.

## The ceiling for compiled rules

`compiled_rule` is `swift/comment-restates-code` written by hand in Rust (hash
sets over the same facts). It finds the same 2 comments across Alamofire as datafox
does.

- On `Session.swift` it takes **0.086 ms against datafox's 7 ms**.
- That is about 80 times faster, for one of the simplest rules there is: 4
  helpers, one negation.

## What I'd do next, in order

1. **Land "a file's rules at once"** (from this branch).
2. **Compile `sites.scm` without tree-sitter's analysis.** RFD0018 made every
   pattern shape-only, with no predicates. Patterns that shape-only are easy to
   compile, at build time, into a Rust matcher over node kinds and fields: one walk
   of the tree, about 1 ms.
   - This removes the 60–90 ms that every Swift and C# CLI or CI run pays.
   - It also removes the server's first-turn compile.
   - The same query file stays the source of truth. A test checks that the
     generated matcher finds exactly what `Query` finds, on each pack's fixtures.
3. **Compile the per-file rules: the JIT, as its own datafox session.**
   - Per-file rules are small and non-recursive, or nearly so.
   - Their relations are a file's facts, typed by the frontend's relation
     declarations.
   - Compiling the pack into specialised Rust at build time (the packs are already
     compiled in) is the simple version. A JIT is only needed for a project's own
     `.anvil/rules`.
   - The prize is per-file rule time going from ~10 ms to well under 1 ms, so a turn
     is mostly parsing.
4. **Only then, extraction driven by the rules.** Push constants and drop unread
   relations, with the demand set's fingerprint in the cache key. It's worth a few
   ms per turn, not tens.
