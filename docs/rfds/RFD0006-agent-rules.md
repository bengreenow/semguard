# RFD0006 - Facts for the rules people give agents: comments and Rust style

- Feature Name: `agent_rules`
- Status: Accepted (by `leostera`, 2026-11-26, "do it")
- Author: `leostera`
- Start Date: `2026-11-26`
- Updated: `2026-11-26`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

Projects tell coding agents how to write code in `AGENTS.md`,
`CLAUDE.md` and their likes. anvil can check those instructions at every
turn, if its facts can express them. A survey of 62 TypeScript and Rust
projects' instructions, and of the anti-slop rule collections people
share, found 457 rules about code. A third of them could be written
with the facts anvil had. The two largest gaps were what comments say
(59 rules) and how Rust is written (28). With this RFD's facts, 40% can
be written as they're stated, and 50% counting heuristics (restating
comments by their words, change narration by its phrases). This RFD:

1. adds **comment facts** for TypeScript and Rust: each comment's kind,
   text and words, and the words of the code a lone comment leads, so a
   rule can tell a comment that restates its code;
2. adds **`rust:syntax(S, Kind, File, Line)`** for the Rust patterns
   instructions forbid: `_` match arms, imports inside functions,
   `..Default::default()`, nested `if let`, `ref` bindings, `let` type
   annotations, `let ... else` and `..` in struct patterns;
3. extracts Rust's comments only when a rule reads them, as they're
   many and Rust's facts are held for the whole project;
4. fixes `rust:crate`, which named crates that share a name (reth's
   dozens of `it` tests) differently from their symbols, so `test_code`
   missed their tests.

With these, the corpus's 28 project rules, a comment pack (12 rules for
TypeScript, 11 for Rust) and a 6-rule Rust style pack run on 15 of the surveyed projects. From the
fact database, after a one-file edit, a TypeScript project is checked in
0.05 to 1.2 s.

## Motivation

anvil's value at every agentic turn is a check that runs in the hook,
on what the agent just wrote, with the project's own rules. The rules
already exist: projects write them for agents, in prose. The question is
how many anvil can state.

The survey (`ai-research`, `personal/anvil/agent-rules-corpus`) read
1,269 rule lines from 62 projects' instruction files and from eight
anti-slop collections (poteto's `unslop` and `ts-best-practices`,
`desloppify`, `slopbrake`, and others). Half are about workflow:
commands, commits, PRs. Of the 457 about code, 33% could be written with
anvil's facts (45% for TypeScript, 17% for Rust), and 58% with one more
family of facts. The two families most rules wait on:

- **What comments say.** Don't narrate changes ("previously", "now",
  "for now"). Don't reference PRs, tickets or chats. Don't restate the
  code (`// Get the user` above `getUser()`). No vague TODOs, banners,
  emoji, commented-out code. Lint suppressions say why. anvil knew that
  a comment led an assertion, not what it said.
- **How Rust is written.** Exhaustive matches without `_`, imports at
  the top, every field set, let chains instead of nested `if let`, `&`
  instead of `ref`. anvil's Rust facts were the graph and signatures.

## Goals

- Every rule above can be written as what it says, in a few lines.
- Comment facts cost a TypeScript check nothing unless a rule reads
  them, and nothing beyond the files checked when one does.
- A rule that restates the code is told from one that explains it with
  words alone, without a model.

## Non-goals

- Judging prose. Whether a comment explains *why* is judgment; these
  facts catch what can be matched.
- Rust syntax checked one file at a time (as RFD0005 does for
  TypeScript). Rust's facts are still project-wide; see Drawbacks.

## Guide-level explanation

```prolog
% .anvil/rules/no-change-narration.dl
% Comments say how the code is, not how it changed.
ts:comment(_, _, Text, File, Line),
matchesRegex(Text, "(?i)\b(used to be|was previously|for now|the old (code|behaviou?r))\b")
```

```prolog
% .anvil/rules/restates-code.dl
% A comment says what the code doesn't: `// Get the user` above
% `const user = getUser(id)` says nothing.
filler("the"). filler("a"). filler("to"). filler("of").
said(C, W) :- ts:comment_word(C, W), !filler(W).
unsaid(C) :- said(C, W), ts:comment_code_word(C, _), !ts:comment_code_word(C, W).
leads(C) :- ts:comment_code_word(C, _).
says(C) :- said(C, _).
ts:comment(C, _, _, File, Line), leads(C), says(C), !unsaid(C)
```

```prolog
% .anvil/rules/no-wildcard-arm.dl
% Match exhaustively: a new variant should be a compile error, not `_`.
rust:syntax(S, wildcard_arm, File, Line), !test_code(S)
```

## Reference-level explanation

### Comments (anvil-ts, anvil-rust)

- `ts:comment(C, Kind, Text, File, Line)` and
  `rust:comment(C, Kind, Text, File, Line)`: each comment. `Kind` is
  `line`, `block` or `doc` (`/** */`; in Rust `///`, `//!`, `/** */`,
  `/*! */`). `Text` is without delimiters, nor a block's leading `*`s,
  trimmed. `C` is the file and the comment's place in it,
  `src/a.ts~c3`.
- `…comment_word(C, Word)`: the words of the text, lowercased: runs of
  letters and digits, split where an identifier's case changes
  (`anvil_graph::words`). Numbers are words.
- `…comment_code_word(C, Word)`: for a comment alone on lines of its own
  (no comment right above or below it), the words of the first line of
  the code it leads, outside strings (`anvil_graph::code_words`). A
  paragraph of `//` lines is several comments whose last line would say
  little alone, so none of them leads code.

TypeScript's comments are syntax facts (RFD0005): extracted per file,
only for rules that read one, never kept. Rust has no comments in
`syn`'s tree, so `anvil_rust::comments` scans the text, past strings,
raw strings, characters and lifetimes. They're kept in the file's
cached summary (summary version 4) but become facts only when a running
rule reads one of `anvil_rust::COMMENTS` (`anvil_rust::Wanted`), as type
facts do.

### Rust style (anvil-rust)

`rust:syntax(S, Kind, File, Line)`: `S` is the innermost item the code
is in. `Kind` is one of `wildcard_arm`, `local_use`, `struct_base`,
`default_base` (`..Default::default()` or `..T::default()`),
`nested_if_let` (an `if let` whose body is only another, neither with an
`else`), `ref_binding`, `let_type`, `let_else`, `rest_pattern`. One
relation with a kind keeps the schema small and lets a new pattern be
added without a new relation.

### `rust:crate`

The graph tells apart crates of one id as `test:it`, `test:it #2`, ….
`rust:crate` now names each crate with its symbol's id, so `within`
joins them.

## As built

> Updated by [RFD0008](RFD0008-rust-syntax-per-file.md): Rust's comments
> are now a file's syntax, as TypeScript's are. They are never project
> facts, a rule that reads them is checked one file at a time, and
> `anvil_rust::Wanted` is the set of Rust relations to write, in place
> of the comments flag described below.

Built as above. Measured on 15 of the surveyed projects, at the commits
the survey pinned, on an M4 Pro under load (times rough; `ai-research`
has the raw data):

- The 28 project rules: 3 to 6 per project; every rule loaded and ran.
  Of those whose counts could be checked by hand, anvil agreed with
  `git grep` where the rule is a pattern (opencode's 132 star imports,
  zed's 6 `mod.rs` files), and found what text can't: re-exports through
  an import (orm), top-level `await` that's really inside a template
  string (vitest, none).
- The comment pack on TypeScript: no cost when unchanged (0.07 to 1.0 s
  from the database), 0.07 to 0.9 s after a one-file edit, as only that
  file is checked again.
- The comment pack on Rust: zed's check from the database took 3.7 s and
  1.7 GB, against 1.4 to 1.8 s and 0.9 GB with the style pack alone.

## Drawbacks

- Rust's comments are project-wide facts, and many: on zed they double
  a warm check's time and memory. Rust needs RFD0005's per-file checks
  before comment rules belong in an agent's hook there.
- A `rust:syntax` kind is a decision about which patterns matter.
  Instructions ask for more (`matches!`, turbofish, closure annotations)
  and each needs a kind.
- Word overlap is a heuristic: a one-word label restates any code that
  says that word (`// Snapshots` above `mock_and_test_snapshots!`).

## Rationale and alternatives

- **Words in the extractor, comparison in the rule.** The extractor
  emits words; the rule decides what's filler and what restating means.
  A `restates(C)` fact would bake one definition in.
- **The code's first line, not its statement.** Linking a comment to the
  statement it leads would need an id for every member and property.
  The first line works for statements, members and properties alike.

## Unresolved questions

- Per-file checks for Rust, and whether comments are the first Rust
  syntax facts to move there.
- Whether comment rules should only see what changed (`--base`): most
  projects' existing comments break their own new rules thousands of
  times.

## Future possibilities

- Package manifests (`npm`, Cargo) as facts: "import a package's
  entry points, not its barrel" needs its `exports` map.
- `ts:jsx_text`, CSS facts, and file lengths, each asked for by a few
  rules in the survey.
