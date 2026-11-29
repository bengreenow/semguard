# Spike: let the rules drive extraction

**Question.** Code changes on every agent turn and rules rarely do. So should the rules
be compiled (ahead of time, or by a JIT) into a fast checker that also decides what
gets extracted?

**Answer.** Compiling the rules and the queries both work. But on a turn through the
server, the rules are 3–16 ms of 13–100 ms. A turn is dominated by re-extracting the
edited file, which costs in proportion to its size, and by resolving the whole project
again. So the inversion that pays most is "the edit drives extraction", not "the rules
drive extraction". Details:

- **Compile the rules: yes.** A small compiler gives the same answers as datafox on
  every rule of every pack. On mac_studio:
  - 1.2–2.7× faster on per-file rules;
  - up to 2.6× faster on whole-project rules;
  - 5.8× faster on the slowest rule.

  That's without generating machine code. A JIT isn't what's missing: what remains is
  loading facts and materialising helper relations, which better plans fix.
- **Compile the queries: yes.** `sites.scm` matched without tree-sitter's query
  compiler finds the same 72,576 constructs in four languages. The 60–90 ms that Swift
  and C# pay on every run without a server drops to 0.3 ms.
- **Let rules decide what to extract: not worth it.** With a pack on, its rules read
  95% of a file's facts.

Everything below is on branch `spike/rule-driven-extraction`. Timings are from
mac_studio (release, one thread, best or median of 7), unless marked "laptop".

## 1. Where a turn's time goes (laptop)

The test case is Alamofire, with an edit to its 85 KB `Source/Core/Session.swift`:

| | CLI (`ANVIL_SERVER=off`) | server (agents' hooks) |
| --- | --- | --- |
| whole turn | 118–127 ms | 72 ms median of 7 |
| summarize the edited file | 72–95 ms | ~17 ms |
| of which compiling `sites.scm` | **~60 ms** | 0: compiled once per process |
| of which parsing / walking / matching | 10 / 5 / 1.4 ms | the same |
| that file's rules | 17–19 ms | 20–25 ms |

## 2. What datafox spends its time on

Profiling one file's rules, warm, the way the server runs them:

- 45% is malloc and free.
- Every solution passes through a `BTreeMap<String, Value>` of bindings, which is
  built, projected and dropped.
- Every derived row is cloned into a relation and its delta.
- The file's facts are re-indexed on every check.

Planning isn't the cost: plans are cached already. There's also no fixed cost per
rule to speak of. One rule, `comment-restates-code`, takes 5.5 of the 8.1 ms.

## 3. anvil-fast: the rules, compiled

`crates/anvil-fast` is about 1,000 lines. It reads datafox's AST (the same parser,
library and rules) and:

- plans each body into steps over numbered slots. The plan uses relation sizes to
  pick the most-bound atom first, and runs a test or a negation as soon as its
  variables are bound;
- interns values: a string is a `u32`, and a regex result is memoised per string;
- stores relations flat, deduplicates them with a hash table of row ids, and builds
  indexes by column mask when a lookup first needs one;
- evaluates recursive strata semi-naively, and supports aggregates;
- applies two rewrites datafox doesn't:
  - **equality as a key:** `(Above + 1) = Line` becomes a column to look up by;
  - **semi-join:** an atom whose bindings nothing later reads stops at its first
    match.

**Correctness: no rule unsupported, and no answer different.** The comparison covers
every per-file rule of all seven packs, on every file of a real project per pack, plus
the project-wide rules:

| | files | facts | rules | rule-and-file answer sets | datafox | anvil-fast | |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Alamofire (Swift) | 101 | 170k | 36 | 3,636 same | 165 ms | 72 ms | 2.3× |
| Polly (C#) | 803 | 358k | 34 | 27,302 same | 389 ms | 235 ms | 1.7× |
| httpx (Python) | 60 | 37k | 27 | 1,620 same | 53 ms | 31 ms | 1.8× |
| fzf (Go) | 91 | 86k | 18 | 1,638 same | 72 ms | 36 ms | 2.0× |
| Gson (Java) | 270 | 159k | 20 | 5,400 same | 204 ms | 97 ms | 2.1× |
| ripgrep (Rust) | 105 | 92k | 9 | 945 same | 105 ms | 39 ms | 2.7× |
| zod (TypeScript) | 479 | 1,565k | 27 | 12,933 same | 316 ms | 262 ms | 1.2× |

Whole-project rules over the same facts:

| Project | Rules | Answers | datafox | anvil-fast | Speedup |
| --- | --- | --- | --- | --- | --- |
| ripgrep | 37 | same | 28.7 ms | 21.1 ms | 1.4× |
| anvil itself | 50 | same | 55.8 ms | 21.6 ms | 2.6× |
| Polly | 2 | same | 4.1 ms | 5.3 ms | 0.8× |
| zod | 2 | same | 0.9 ms | 0.7 ms | 1.2× |

**In the pipeline.** `ANVIL_FAST=1` makes `FileChecks::check` use anvil-fast. Full
checks of all seven projects report the same violations either way.

**The ceiling.** `comment-restates-code` on `Session.swift`:

| | per run |
| --- | --- |
| hand-written Rust | 0.053 ms |
| anvil-fast | 0.56 ms |
| datafox | 3.3 ms |

**What's left in anvil-fast, and why a JIT isn't the next step:**

- **Loading facts.** Interning a `FactSet` of `Arc<str>` is half of zod's time (202 of
  397 ms on the laptop). A frontend that emitted interned columns would remove it.
- **Materialising helpers.** `said` and `unsaid` are each built as a relation, with a
  hash per row, and joined again afterwards. Inlining a helper that's used once, and
  fusing the steps, closes most of the remaining 10× to the hand-written ceiling.
- Both are things a compiler does to plans. Machine code would only speed up the
  loop around them.

## 4. sites.scm without tree-sitter's query compiler

`anvil_lang::matcher` parses a query and matches it in one walk of the tree. It
supports node kinds (with supertypes), fields, anchors, wildcards, anonymous nodes,
alternations of kinds, and captures. That's all RFD0018 allows a construct query to
use.

| | constructs | differ | compile: `Query` | compile: matcher | match: `Query` | match: matcher |
| --- | --- | --- | --- | --- | --- | --- |
| Swift (Alamofire) | 14,393 | 0 | 57.4 ms | 0.31 ms | 49.7 ms | 33.8 ms |
| C# (Polly) | 40,286 | 0 | 67.0 ms | 0.39 ms | 133.5 ms | 264.8 ms |
| Go (fzf) | 9,866 | 0 | 0.95 ms | 0.16 ms | 40.8 ms | 26.2 ms |
| Java (Gson, laptop) | 8,031 | 0 | 4.5 ms | 0.22 ms | 93.7 ms | 56.6 ms |

One difference showed up and was fixed: tree-sitter's `(_)` doesn't match a parse
error. C#'s matching is unoptimised: it allocates each node's children per pattern.

## 5. Rules choosing what to extract

The edited file's 7,109 facts, against what the Swift pack reads:

- **Never read:** `swift:import`, `module_of`, `swift:param(s)`, `swift:returns`:
  about 5%.
- **`swift:comment_word`:** 61% of the facts, read by one rule.
- **`call` constructs:** 199 of 258, read by one rule that wants only `Task` and
  `onAppear`.

Pushing constants and unread relations into extraction would save a slice of walk,
match and facts, about 8 ms for this file. That's worth doing after the rest, not
before.

## 6. A turn through the server

Each project gets an edit to one large file, checked through the server. These are
medians of 9 on mac_studio:

| | turn | loading summaries | resolving names | rules (per file + project) |
| --- | --- | --- | --- | --- |
| Alamofire (85 KB Swift file) | 35 ms | 19 | 4 | 10 |
| Polly (6 KB C# file) | 56 ms | 23 | 14 | 15 |
| ripgrep (Rust) | 82 ms | 36 | 15 + 9 references and facts | 15 |
| zod (182 KB TS file) | 96 ms | 93 (`ts.sync`) | | 2 |
| fzf (257 KB Go file) | 100 ms | 80 | 3 | 16 |
| Gson (60 KB Java file) | 43 ms | 11 | 17 | 11 |
| httpx (66 KB Python file) | 13 ms | 3 | 4 | 5 |

The per-file stage, with one engine at a time (medians of 15, two rounds):

| | datafox, serial | datafox, rules in parallel | anvil-fast, serial |
| --- | --- | --- | --- |
| Alamofire | 15 ms | 9.5 ms | 9.9 ms |
| Polly | 13.5 ms | 10.8 ms | 12.6 ms |
| ripgrep | 6.6 ms | 3.5 ms | 5.6 ms |

**Within a turn, "loading" is almost all re-summarizing the edited file.** Reloading
every other file's cached summary takes 1.5–6 ms.

| edited file | summarizing it |
| --- | --- |
| fzf `terminal.go`, 257 KB | 78–81 ms: parse 27, query matching (`tags`, `imports`, `sites`) about 50 |
| Alamofire `Session.swift`, 85 KB | 47–60 ms without a server, most of it the query compile |
| Gson `Gson.java`, 60 KB | 11–13 ms |
| httpx `_client.py`, 66 KB | 1–3 ms: Ruff's parser |
| zod `schemas.ts`, 182 KB | about 80 ms of `ts.sync` (12 ms with no edit) |

**Reparsing from the last tree** (tree-sitter's incremental parse, after a one-line
edit to `terminal.go`, laptop): 0.25 ms, against 39 ms from nothing.

## What I'd build, in order

In order of what a turn gains:

1. **The edit drives extraction.**
   - **Keep the trees:** the server keeps each recently edited file's tree, and
     reparses from it. That takes 27–40 ms of parsing to well under 1 ms.
   - **Only the changed part:** re-run the queries and the walk on tree-sitter's
     changed ranges only, and splice the result into the file's summary by
     declaration. That removes the ~50 ms of matching on large files. It's the
     biggest single win per turn, and the hardest.
   - **The same for the resolver:** re-resolve only what the changed declarations
     touch. That's 4–24 ms per turn now.
2. **A file's rules at once** (`files.rs`). It's on this branch: half the edited
   file's rule time, and the same answers.
3. **The matcher for `sites.scm`**, with a test that it finds what `Query` finds on
   each pack's fixtures. That removes 60–90 ms from every Swift and C# run without a
   server, and from the server's first turn.
4. **anvil-fast as the engine for per-file and project rules**, behind a
   differential test against datafox on the fixtures and these seven projects.
   Then, in order of payoff:
   1. frontends emit interned facts;
   2. inline helpers used once, and fuse steps;
   3. keep the symbols and the regex memo in the server.

   It belongs in datafox (or as datafox's compiled backend), not in anvil, since the
   language is datafox's. I'd do that in its own session.
5. **Only then, rules choosing what's extracted.**
