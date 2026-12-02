# RFD0023 - Extraction records what's written and where; rules define the rest

- Feature Name: `rules_hold_every_definition`
- Status: Superseded by RFD0024 (steps 1–3 landed; remaining work subsumed by RFD0024)
- Author: `leostera`
- Start Date: `2026-11-30`
- Updated: `2026-12-01`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

RFD0018 took verdicts out of extraction, but not definitions. Nine
relations still compute a definition that one rule depends on. Examples:
what nests and that `else if` doesn't add a level, which comment belongs
to which code, and what forwarding looks like. Their rules only compare
the answer to a threshold. This RFD moves each definition into its rule:

- Frontends record what's written and where: constructs, how they're
  nested and the field each is written in, the lines comments and code
  start and end on, and counts of things written.
- Every definition built on those facts is Datalog, in the pack that uses
  it.

Each change lands only when every pack fixture, all eight comparison
projects, and clippy's parity crates find the same violations as before.

So far, project counts, comments and nesting in five languages have
moved, each finding the same violations. Rust's nesting is defined and
agrees with its frontend's count on every function, but it can't land
yet: Rust's constructs are the project's facts, not its files', so the
definition would be derived over every file on each check. That, and
`undocumented-unsafe`, wait on Rust's constructs being its files'
syntax, as every other language's are.

## Motivation

The layers are meant to be source → facts → Datalog queries → results.
`leostera` asked whether extraction embeds query-specific heuristics. An
audit of every relation in every catalog found that it does, in three
ways:

- **Adjacency.** Extraction decides which comment leads which code, and
  rules see only the result:
  - `rust:syntax_part(U, trailing, …)` holds the comments clippy's
    `undocumented_unsafe_blocks` would read above an `unsafe`. To find
    them, `safety.rs` climbs to the statement the way clippy does.
  - RFD0018 named this exact case as a verdict it removed: "how far above
    an `unsafe` a `SAFETY:` comment may be". `604bdc5` and `5c11a56` put
    it back, to match clippy.
- **Measures with a definition.** `nesting` counts the grammar's `NESTS`
  node kinds, minus an `else if`. A rule that wants to count closures, or
  `else if`, can't.
- **Patterns.** `rust:forwards` is "a body that is one call passing the
  parameters in order", matched in Rust code. `ts:block_like` is ESLint's
  term for the statements `padding-line-between-statements` treats as
  blocks.

Each costs what RFD0018's verdicts cost:
- A change of definition is a change of extractor, a summary version, and
  every file read again.
- A project can't make its own call without writing Rust.
- The rule hides its logic: `deep-nesting.dl` is `D > 4`.

It also works against flexibility, which is half of what anvil is for. A
team that counts nesting differently should be able to write one `.dl`
file.

## The audit

Every relation in `anvil-lang`, `anvil-lang-rust`, `anvil-lang-ts`,
`anvil-lang-csharp` and `anvil-graph`, against the rules that read it:

| Relation | Read by | The definition it holds |
| --- | --- | --- |
| `L:nesting` (Go, Java, Swift, C#, Python, Rust) | `deep-nesting` | what nests; `else if` adds no level |
| `L:comment_code_word` (all seven) | `comment-restates-code` | a comment on lines of its own, with no comment right above or below it, leads the next line of code |
| `rust:syntax_part(U, trailing \| opening, …)` | `undocumented-unsafe` | which comments lead an `unsafe`, read as clippy reads them |
| `rust:forwards` | `no-forwarding` | a body that is one call, passing the parameters in order |
| `rust:delegates` | nothing | the same, for a method of `self` |
| `rust:impl_count` | `single-impl-trait` | a count of `rust:trait_impl`, across the project |
| `ts:comment_before` | the anti-slop pack | a comment right before an assertion |
| `ts:documented` | the anti-slop pack | a comment on a line of its own leads the statement |
| `ts:block_like` | the anti-slop pack | ESLint's "block-like" statements |

Some relations stay as they are, because they hold no rule's definition:

- `rust:body_hash`, `rust:body_shape` and `ts:repeated` are fingerprints
  of what's written.
- `ts:multiline`, `ts:next_statement` and `ts:exported` say what's
  written.
- The graph's derived relations (`within`, `module_of`, `fan_in`, `dep`,
  `scc`) are generic graph algorithms. No rule shapes them, and they stay
  native for speed.
- `rust:code_lines` counts the lines that hold a token of a function's
  signature or body. That's a count of what's written. Only its
  documentation changes: it names clippy's lint.
- `rust:test_only` is an item's compilation condition: `#[cfg(test)]`, or
  a test harness's attribute. The resolver uses it too: a `#[cfg(test)]`
  method can't be called from code that isn't. Defining it again in
  Datalog would make two definitions that could disagree.

## The boundary, sharpened

A frontend records:

- what RFD0018 lists: the graph, constructs with their parts as written,
  and calls;
- **where things are written:** each construct's first and last line,
  each comment's first and last line, and whether code shares those lines
  with it;
- **how constructs nest:** the innermost construct around each one
  (`syntax_in`), and the tokens that place one in another: an `if`
  written after another's `else` has that `else` as its part;
- **counts of what's written:** parameters, lines, blank lines.

It never records a definition: which kinds nest, which comment leads
which code, what a pattern of calls means, or which lines count. Those
belong in `.dl` files, in the library of the pack that needs them.

## The changes

### Nesting

Frontends stop counting. Each records its control-flow statements as
constructs, in `syntax`, and `syntax_in` already says which construct is
the innermost around each. What makes an `else if` is a shape, and
`sites.scm` captures shapes: an `if` written after another's `else` has
that `else` as its part.

```
(if_statement
  "else" @if.else
  alternative: (if_statement) @site.if)
```

A shape works where a field name wouldn't: Swift's `if` has no
`alternative` field, and its `else if` is an `if` right after an `else`.

Each pack's library defines nesting, as Go's does:

```
go_nests(if).
go_nests(for).
...
go_else_if(X) :- go:syntax_part(X, else, _, _, _),
  go:syntax(X, _, if, _, _).
go_level(X) :- go:syntax(X, _, Kind, _, _), go_nests(Kind),
  !go_else_if(X).
go_around(X, X) :- go_level(X).
go_around(X, A) :- go_around(X, M), go:syntax_in(M, A),
  go:syntax(M, S, _, _, _), go:syntax(A, S, _, _, _).
go_depth(X, count(A)) :- go_around(X, A), go_level(A).
go_nesting(S, max(D)) :- go_depth(X, D), go:syntax(X, S, _, _, _).
```

A construct's depth is how many levels are around it, itself among them,
up to the declaration it's written in. A declaration's nesting is its
deepest construct's. Java's also leaves types out, as the frontend's
count did: a static initializer's code is its class's.

The rules and their thresholds don't change. The frontend's count stays
until every summarized language's library reproduces it, declaration by
declaration, on its fixture and on the comparison projects. Then it's
deleted in one change.

Rust's frontend counted levels its own way, and its library keeps that
way: a level is each block (written as an expression, or as an `if`'s
branch), each arm of a `match`, each loop and closure, and each `unsafe`
and `async` block. An `if`'s condition and a `match`'s scrutinee are
outside its levels, so branches are levels, not the `if`, and an
`else if` needs no exception. An arm's or a closure's own block is
theirs. The frontend never saw inside a macro call, so the frontend now
records each macro call as a construct, and the library leaves out what
its arguments hold. That takes seven construct kinds Rust didn't record:
`block`, `loop`, `while`, `for`, `closure`, `async` and `macro`, with a
block's `label` and its `body_of`.

### Comments and the code they lead

Comments gain `L:comment_beside(C, Side)` and `L:comment_run(C, Next)`.
`Side` is `before` when code precedes the comment on its first line, and
`after` when code follows it on its last line. `Next` follows `C` with
nothing but whitespace between, as a paragraph's lines do.

`L:comment_code_word(C, Word)` keeps its words: those of the first line of
code after the comment, outside strings. It no longer asks whether the
comment is alone. "On lines of its own, with no other comment right above
or below" becomes `comment-restates-code`'s own rule:

```
alone(C) :- go:comment(C, _, _, _, _), !go:comment_beside(C, _),
  !go:comment_run(_, C), !go:comment_run(C, _).
leads(C) :- alone(C), go:comment_code_word(C, _).
```

The anti-slop pack's `ts:comment_before` and `ts:documented` become joins
of the same kind: comment lines against `ts:statement` lines and
`ts:expr` lines.

### `undocumented-unsafe`

`safety.rs` stops choosing comments. For each `unsafe`, the frontend
records the chain of syntax around it as constructs:
- each with its kind and first line, and the line of an assignment's `=`;
- the block, match arm, struct field or macro call that ends the chain;
- the attributes above it, with their lines.

The pack's library then states clippy's reading as Datalog:
- the lines to look above;
- the run of comments right above a line, past blank lines and one-line
  attributes;
- the floors at a function's first line and at the item before an
  `unsafe impl`.

Its rule reads comments and constructs together. Rust's comments are
its files' syntax, and its constructs are the project's facts, and a
rule reads one file or the project. So this step, too, waits on Rust's
constructs being its files' syntax.

The parity `5c11a56` and `d7b0cae` measured must hold. Every finding of
clippy's is still found: memchr 2, bytes 64, regex-automata 17, smallvec
39, triomphe 68 and tokio 360. anvil's extras, in code behind features or
cfgs clippy didn't build, stay as they are: smallvec 49, triomphe 70,
thread_local 4 and tokio 585.

### Patterns

- `rust:forwards` becomes Datalog over neutral facts:
  - a new `rust:body_expr(F, Site)`: `F`'s body is the one expression
    `Site`;
  - that expression's construct, with its callee resolved through `ref`;
  - its arguments in order;
  - `rust:param`.
- `rust:delegates` has no reader and goes.
- `ts:block_like` becomes the example's rule, over a statement's last
  token and the calls it makes.

### Counts across the project

`rust:impl_count` becomes `count` over `rust:trait_impl`, in the Rust
library. A count within one construct (a function's parameters, its lines)
is what's written. A count across the project is a derivation, and
derivations are Datalog.

## How it's measured

- **Identity.** Before and after, compare:
  - each pack's `expected.txt`;
  - `cmpb.py` on Alamofire, Polly, ripgrep, zod, fzf, Gson, httpx and
    Django (violations with their bindings);
  - for `undocumented-unsafe`, `parity.sh` on the six crates and on tokio.
- **Cost.** `bench/turns.py` and `bench/stages.py` on mac_studio, for the
  edit turn, the reused turn and the cold check, with facts counted per
  check. Definitions in Datalog join more facts than a frontend's loop
  does, and that cost is reported, not hidden.

## Order

1. Counts across the project: one library rule.
2. Comments.
3. Nesting, one frontend at a time: Go and Java share the grammar walk,
   then Swift and C#, then Python, then the count deleted. Then Rust.
4. Patterns.
5. `undocumented-unsafe`.

Each step is its own commit. A summary version is bumped only where
facts change.

## Results so far

| Step | Commit | Same violations on |
| --- | --- | --- |
| `rust:impl_count` as `count` | `eea6f7f` | every fixture, the 8 projects, anvil, 7 crates |
| comments: `comment_beside`, `comment_run` | `67a3814` | every fixture, the 8 projects, anvil, 7 crates |
| Go and Java nesting | `c6c81f0` | fzf, Gson, Alamofire, Polly, httpx |
| Swift and C# nesting | `2be7ff2` | Alamofire, Polly |
| Python nesting | `ebb4669` | httpx, Django |
| the frontends' count deleted | `769d212` | every fixture, the 8 projects |

Each library's nesting was compared with its frontend's count,
declaration by declaration, before the count went: fzf 651, Gson 612,
Alamofire 1,301, Polly 3,407, httpx 447 and Django 12,291 declarations,
none different, missing or extra. C#'s frontend took any `if` in an `if`
for an `else if`, so it counted a braceless `if (a) if (b)` as one level.
The library counts two. Polly writes none.

What it costs, on the laptop (alternating builds, per step):

| Step | Project | Syntax rows | Edit turn | Cold check |
| --- | --- | --- | --- | --- |
| `c6c81f0` (add Go/Java nesting) | fzf | 24,886 → 27,597 | 46.6/47.0 → 49.2/50.2 ms | 114.8 → 116.4 ms |
| `c6c81f0` | Gson | 27,773 → 30,975 | 16 ms, unchanged | 123.1 → 127.6 ms |
| `2be7ff2` (add Swift/C# nesting) | Alamofire | 32,514 → 38,791 | 17.3/17.2 → 17.7/17.6 ms | 102.0 → 105.7 ms |
| `2be7ff2` | Polly | 82,482 → 103,117 | within noise | 245.9 → 242.6 ms |
| `769d212` (delete frontend walk) | fzf | unchanged | 50.4/50.2 → 47.7/47.5 ms | 117.8 → 111.0 ms |
| `769d212` | Gson | unchanged | — | 130.6 → 128.3 ms |
| `769d212` | Alamofire | unchanged | — | 110.6 → 106.7 ms |

Deleting the frontend's walk gave back most of what the library's
nesting added.

Rust's nesting, on `spike/rust-nesting`, agrees with its frontend's
count on every function that nests: 14,109 of them, in ripgrep 862,
anvil 1,237, bytes 179, memchr 340, regex-automata 800, smallvec 94,
thread_local 23, tokio 2,717, triomphe 91 and rust-analyzer 7,766. All
of these find the same violations: rust-analyzer 7,427, 183 of them
`deep-nesting`. But Rust's constructs are the project's facts, so the
library runs over every file on every check:

| Project | Facts | Edit turn (corrected) | `library` |
| --- | --- | --- | --- |
| ripgrep | 138,975 → 152,017 | 62.0/61.6 → 71.9/71.2 ms | 2.6 → 10.2 ms |
| rust-analyzer, cold | 1,009,092 → 1,074,512 | 3.26 → 4.71 s | 67 → 557 ms |

The remaining steps (Rust's constructs per file, Rust nesting,
`undocumented-unsafe`, `rust:forwards`, and the TypeScript leaks) are
subsumed by RFD0024, which unifies all seven languages onto one pipeline
and replaces rule-chosen construct lists with full-AST small facts.

## Invariants

- No frontend computes a relation that only one rule's definition gives
  meaning to.
- A relation's documentation says what's written and where, and names no
  incumbent's lint.
- Each step finds the same violations on every fixture and comparison
  project. Where it doesn't, the difference is explained and kept only if
  it moves anvil closer to the incumbent.

## Alternatives

- **Keep definitions in extraction for speed.** Their rules would stay
  one lookup. That trades the flexibility anvil exists for against
  milliseconds that haven't been measured. If a definition in Datalog
  costs a turn too much, the fix is datafox, or rules choosing what's
  extracted, as the rule-driven-extraction spike that RFD0019 cites
  proposed. It isn't a definition hidden in Rust.
- **Allow neutral-sounding measures.** "Nesting depth" sounds like a fact,
  but which constructs count is exactly what linters disagree on:
  - clippy's `excessive_nesting` counts blocks;
  - revive's `max-control-nesting` counts control structures;
  - PMD's `AvoidDeeplyNestedIfStmts` counts only `if`s.

  Calling it a fact is how it got into extraction.
- **Enforce with a test over relation docs.** A test that rejects "as
  clippy's" in a catalog would catch the wording and miss the substance.
  The invariant lives in `AGENTS.md` and is applied in review, as
  RFD0018's is for parsers other than tree-sitter.
