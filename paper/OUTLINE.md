# semguard papers: outline and novelty assessment

Status: proposal, for Leo's review before drafting. Toolchain, typography and
build follow `spock/main/paper` exactly: single-column `article`, `mathpazo` +
`inconsolata`, `booktabs`/`tabularx` tables, TikZ pipeline figure in the
`vulcan` palette, `plain` BibTeX, `tectonic -X compile`.

## Two papers, like Spock's

1. `semguard.tex` → `semguard.pdf` (`semguard.leostera.dev/paper.pdf`): the
   systems paper. What semguard is, how a check is built, what it costs per
   agent turn, and how it compares to the incumbents.
2. `locality.tex` → `locality.pdf` (working title, see below): the small
   focused paper on the one idea that is semguard's own.

## Paper 1: systems paper

Title: *semguard: Whole-Program Datalog Rules at Every Agent Turn*

Abstract claims, every number from `bench/results/` or an RFD:
- 50 languages, 993 rules in 52 packs (README at `77a8b49`); rules are Datalog over facts, run by datafox.
- Edit-to-report on 7 pinned projects (M1 Ultra, 2026-12-02, medians of 7):
  ripgrep 56 ms vs clippy 639, zod 77 vs ESLint 595, Alamofire 28 vs SwiftLint 106,
  swift-nio 53 vs 189, httpx 16 vs Ruff 16, django 182 vs Ruff 154, uv 250 vs clippy 4.39 s.
- Replay finds the same facts as a full resolve on 1,500 random projects × 10 edits; 17
  planner mutations are each caught.

Sections:
1. Introduction: a check after every agent turn. The pi-semguard loop (record at turn
   start, hand back what the turn introduced). Figure: `env-chokepoint` + `layers`
   rules and their output. Four things a turn asks: one file, the whole program, the
   call graph transitively, only what's new (baseline).
2. Writing rules. Datalog surface, library `.dl`, packs, `semguard query`, MCP code mode
   (RFD0011/0012). Facts, not verdicts (RFD0018/0023): extraction records what's
   written; every threshold and definition is Datalog. Example: nesting defined in
   `rust.dl`.
3. Architecture: one pipeline (RFD0024). TikZ figure: walk → load (FileCache /
   incremental reparse) → resolve (replay) → file rules (ephemeral full-AST small
   facts, cached answers) → project rules (graph). Crate table with LOC (tokei).
4. Two tiers of facts. Big facts (`FileSummary`, cached, resolved into one `Graph`)
   vs small facts (`L:node/parent/text/comment*`, dense u32 ids, never on disk).
   Scope inferred from the relations a rule reads (`rules.rs::scope`); per-file answers
   keyed by (content digest, context digest, rule digest). Spike numbers (fzf
   `terminal.go`: 82,924 CST nodes, 22–30 ms).
5. A turn costs what it changed (RFD0019–0022). Stat + racy window, directory listing
   reuse, resolution replay under lookup sets ("hashes route, never decide"), aggregate
   folding in datafox, write-behind cache, incremental reparse, byte-for-byte report
   serving. Stage tables from `stages.py`.
6. The server and its correctness. Freshness protocol (RFD0002) and cache invalidation,
   specified in Spock (`specs/*.spock`) with bug models that each fail: no racy window,
   racy-against-now, no context digest, skipping `opened.holds()`, skipping input checks.
7. Languages. Native frontends (syn, oxc, ruff) vs tree-sitter `Grammar` crates
   (`each_grammar!`), the shared `semguard-lang`, what a language crate adds (Go
   packages, Java `package`, Ruby `require_relative`). The tree-sitter survey (422 →
   215 buildable grammars).
8. Evaluation. (a) turns.py: cold/edit/declare/reused + RSS on 8 projects; (b)
   defects.ts against clippy/ESLint/oxlint/Biome/SwiftLint/Ruff; (c) parity: anti-slop
   424/427 RuleTester cases, clippy parity crates, RFD0017's ripgrep audit; (d) replay
   differential + mutation testing; (e) what we chose not to ship (mimalloc: 4–17% faster,
   10–129% more RSS).
9. Related work. Table like Spock's: semguard vs CodeQL, Semgrep, Glean, Soufflé/Doop,
   IncA, clippy/ESLint/Ruff, Salsa/rust-analyzer, Zinc.
10. Limitations and roadmap. No control flow or data flow; types only as written (Rust's
    via rust-analyzer); no `--fix`; whole-program numbers are 8 projects in 7 languages,
    not 50.

## Paper 2: is there a genuinely novel core?

Short answer: yes, one, and it is narrower than "semguard". The individual pieces all
have prior art. What is new is a discipline that turns agent-turn checking from an
incremental-Datalog problem into a memoization problem, and a correctness argument for it.

### What is not novel (and the paper must say so)

- Datalog over extracted code facts: CodeQL/QL (Avgustinov et al. 2016), Doop/Soufflé
  (Bravenboer & Smaragdakis 2009; Jordan et al. 2016), Glean (Meta), LogiQL, Flix.
- Incremental Datalog for static analysis: IncA (Szabó et al. OOPSLA 2016, 2018),
  DRed, differential dataflow / DDlog, Laddder.
- Demand-driven incremental computation with early cutoff: Salsa / rust-analyzer,
  Adapton, Build Systems à la Carte (Mokhov et al. 2018).
- Name-based invalidation of separate compilation: sbt/Zinc name hashing (2014),
  Kotlin and Java incremental compilers.
- Per-file pattern linting over tree-sitter: Semgrep, ast-grep, GritQL.
- Racy-stat file caching: Git's racy-git handling.

### Thesis (candidate)

*Locality-scoped Datalog.* If each relation is typed by locality (a file's syntax, or the
project's graph) and a rule's scope is inferred from the relations it reads, never mixing
the two, then:

1. A file-scoped rule's answers are a function of (file content, the file's slice of the
   resolved context, rule + library digest). They can be memoized per file, and the
   whole AST never needs to be stored: it is materialized only on a cache miss, in dense
   ids, and dropped.
2. A project-scoped rule reads only the name graph, which is small (declarations,
   imports, references) and maintained by *replay*: a file's resolution is reused unless
   its content changed or a name in its syntactically-derived lookup set changed.
3. Neither tier needs general incremental view maintenance (DRed / differential):
   correctness reduces to two key-completeness obligations, (a) the context digest covers
   everything a file rule reads outside the file, and (b) the lookup set over-approximates
   every name resolution may query.

Delta over related work:
- vs CodeQL / Glean: they persist the full AST/IR in a database. semguard persists
  neither; only summaries and answers live on disk, so a cold checkout's cost is parse,
  and a warm turn reads the edit.
- vs IncA / differential Datalog: no DRed, no timestamps, no counting. Locality is decided
  statically from the rule text, and the incremental unit is the file, which matches
  what an agent's turn changes.
- vs Semgrep: same per-file cheapness, but the same language also reaches the whole
  program (cycles, layers, transitive reach) and every language shares one graph schema.
- vs Salsa: dependencies are derived *syntactically* from summaries ahead of time, not
  recorded dynamically during execution; that is what makes it cheap to build for 50
  frontends. It is closest to Zinc's name hashing, generalized from one compiler to a
  language-agnostic resolver, with ordered first-declaration semantics and an
  import-closure fixpoint (Python).

Evidence we already have: 1,500 random projects × 10 edits, fact-for-fact equal to a
full resolve; 17 planner mutations each caught; 27 scripted edits on 6 real projects;
Spock models of cache invalidation with three bug models (including the missing
`#[cfg(test)]` context digest, which is exactly obligation (a)); and turn latencies.

What it would need to be a real paper rather than a rationale:
- A formal statement: semantics of two-scope programs, memoization soundness given
  (a), replay soundness given (b). Mechanized in Lean 4 like Typed TLA's (small: finite
  maps, stratified Datalog), or at least proved on paper and model-checked with Spock.
- A sharp negative result: why mixing scopes breaks it (the `scope()` error today), and
  what's lost (no file rule may read a project relation; Rust's `within` and `test_only`
  are passed in the context slice instead).
- One measurement against an incremental-Datalog baseline (e.g. the same project rules
  in DDlog or Soufflé re-run from scratch), not only against linters.

Working title: *Locality-Scoped Datalog: Whole-Program Code Rules at the Cost of an Edit*.

### Weaker candidates considered and set aside

- RFD0021's lookup-set replay on its own: closest to Zinc; a section, not a paper.
- Facts, not verdicts (RFD0018/0023): a design principle with a strong empirical
  argument (full-AST extraction is no slower than rule-shaped extraction), not a result.
- The server freshness protocol: a good Spock case study; belongs in the systems paper.

## Claims in the brief to correct before drafting

- "sub-100 ms across 50 languages": measured on 7–8 projects in 7 languages. Five of
  seven are under 100 ms; django is 182 ms and uv 250 ms (README, 2026-12-02). The paper
  will state it per project.
- "WASI WASM": semguard reads WebAssembly *text* (`.wat`/`.wast`) as one of its 50
  languages; there's no WASI build of semguard. Unless Leo means a planned target.
- The RFDs say `anvil`; the paper says semguard and notes the rename once.
- Rule packs are still landing (wave 1–2, universal rules): rule counts are frozen at
  the commit the paper is built from and stated with it.

## Build

```sh
brew install tectonic
tectonic -X compile semguard.tex
tectonic -X compile locality.tex
```
