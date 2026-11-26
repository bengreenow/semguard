# RFD0008 - Rust's comments, checked one file at a time

- Feature Name: `rust_syntax_per_file`
- Status: Accepted (by `leostera`, 2026-11-26, "push then carry on")
- Author: `leostera`
- Start Date: `2026-11-26`
- Updated: `2026-11-26`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

Rust's comments (`rust:comment`, `rust:comment_word` and
`rust:comment_code_word`) are now a file's syntax, as TypeScript's are
(RFD0005). They are never project facts. A rule that reads them sees one
file's comments, is checked per file, and what it finds in a file is
kept by the file's path and content. On zed, the comment rules from
RFD0006 took a check after a one-file edit from 2.31 s to 0.69 s, with
the same 1,718 violations.

## Motivation

RFD0006 made Rust comments project-wide facts, written only when a rule
read them. On zed, with the ten comment rules, every check:

- wrote a row for every comment and every word in one (`rust.facts` 325 ms);
- evaluated the library over all of them (520 ms);
- evaluated the rules over all of them (870 ms, 855 of it
  `comment-restates-code`).

A one-line edit therefore cost as much as a check where nothing changed:
2.3 s, against 0.7 s for the Rust style rules.

TypeScript doesn't have this problem because its comments are syntax.
Its comment rules are checked as each file is extracted, and only files
that changed are extracted again.

## Goals

- A rule that reads Rust's comments costs, after an edit, what checking
  the edited file costs.
- What every rule finds is unchanged.
- One model for both languages: a file's syntax is read one file at a
  time, never joined with the project's facts.

## Non-goals

- Making `rust:syntax` a file's syntax. Its first column is a symbol id,
  which name resolution makes, and its rules (`artifacts/packs/rust-style`)
  take about 6 ms.
- Rust facts beyond the syntax for a file's rules (TypeScript's file
  rules read `symbol`, `within` and the like, which its per-file
  extraction has; Rust's per-file facts are its syntax alone).

## Guide-level explanation

A rule whose relations, through the library, are all Rust syntax is
checked one Rust file at a time:

```prolog
% No TODO without a ticket.
rust:comment(_, _, Text, File, Line), startsWith(Text, "TODO"), notContains(Text, "#")
```

A rule that reads Rust syntax and a project relation fails to load, as a
TypeScript syntax rule does:

```
reads a file's syntax (`rust:comment`), so it's checked one file at a time, and
`defined_at`, which is the project's: a rule reads one file, or the project
```

So does one that reads both languages' syntax. `anvil facts --file
src/lib.rs` prints a Rust file's syntax, and `anvil query` answers a
query over Rust syntax file by file.

## Reference-level explanation

- `anvil_rust::SYNTAX` lists the three relations, and
  `anvil_rust::syntax_facts(path, summary)` makes them from a file's
  `FileSummary`, which already holds its comments. The resolver no longer
  writes them.
- `anvil_rust::Analysis::sources` holds every module file with its
  digest and summary. `anvil_rust::sources` loads just these, with no
  name resolution, for queries.
- `Scope::File(Language)` replaces `Scope::File`.
  `FileChecks::new(library, rules, language)` picks that language's file
  rules, and keys what they find by the rule's digest and that language's
  extractor key.
- `anvil_check::rust_files::check` evaluates each source's syntax facts,
  in parallel, unless the cache holds answers for its path and digest
  under every rule's key. It keeps every file's answers in one blob per
  worktree (`trees/<worktree>.rust-checked`, through `FileCache::keep`),
  rewritten only when a file was checked or one is gone. Reading the
  answers from separate files would cost an open and a close each, which
  is what the per-file summary reads cost today.
- Queries are answered over the sources and keep nothing: their answers
  aren't the project's.

## As built

zed (2,023 Rust files) with the ten per-file comment rules of
`artifacts/packs/comments-rust`; `comment-allow-lint` reads
`rust:attribute` and stays project-wide. The baseline is `a139c8b`, so
"before" excludes `d3418ea`'s Rust relations gating (it accounts for
`rust.facts` 325 → 60 ms). Single runs, load about 5:

| run | before | after | after: `rust.files` |
| --- | --- | --- | --- |
| from nothing (`--no-cache`) | 4.39 s | 3.05 s | 242 ms |
| nothing changed | 2.31 s | 0.65 s | 5 ms |
| one file changed | 2.31 s | 0.69 s | 14 ms |

The 1,718 violations are identical, row for row, on every run. So are
the 6,318 of `artifacts/packs/rust-style`, which reads no syntax.

`crates/anvil/tests/cli.rs` (`a_rule_that_reads_rusts_comments_…`) checks:

- violations with the cache equal those without it, across edits that
  add and remove comments;
- a query is answered per file;
- `anvil facts` prints a Rust file's syntax with `--file` and refuses to
  print it without.

`rules.rs` tests the scopes and both load errors.

## Drawbacks

- A Rust rule that joined comments across files, or with symbols
  (`defined_at`), loaded before and fails to load now. None of the 28
  projects' rules or the packs did.
- A rule can't relate a comment to the item it documents through the
  graph. TypeScript has the same limit; `rust:comment_code_word` carries
  the words of the code a comment leads instead.

## Rationale and alternatives

- **Keep the comments project-wide and check comment-only rules per
  file anyway.** Wrong answers for any library relation that joins
  comments across files, with nothing to say so.
- **Per-file facts with symbols.** It would let a rule join a comment to
  its item, but a file's symbol ids come from resolving the whole tree,
  so its answers would need the resolution's key (RFD0007), not only the
  file's digest.

## Unresolved questions

- Should `rust:syntax` move to a file's syntax too, with ids that don't
  need resolution (`path~sN`, as comments have)?

## Future possibilities

- The rest of a warm Rust check on zed: loading summaries (140 ms, an
  open and a close per file), the resolutions blob (about 110 ms), and
  replaying references (about 105 ms).
