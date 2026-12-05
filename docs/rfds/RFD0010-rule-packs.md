# RFD0010 - Rule packs

- Feature Name: `rule_packs`
- Status: Accepted (by `leostera`, 2026-11-27, "anvil should ship with a large battery of rules based on the top de-slop and high-quality skill files out there for rust, typescript, swift, and c#")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil ships 182 rules in 6 packs, compiled into the binary. A project
turns a pack on in `anvil.toml` (`packs = ["rust", "structure"]`), and
every rule of the pack is checked with the project's own. Each pack
states what the most-used agent skill files, de-slop tools and agent
instructions for its language ask, wherever a fact says it: `rust` (47
rules), `typescript` (31), `swift` (38), `csharp` (39), `structure` (4,
for any language) and `anti-slop` (23, Dillon Mulroy's oxlint rules). A
pack's rule is named `<pack>/<rule>`. The project can set its severity,
and otherwise the pack's default applies. `anvil init` turns on the packs
for the languages it detects.

## Motivation

anvil's goal is to catch slop at every agentic turn. A project had to
write its own rules first, so a new project caught nothing. The rules
agents are asked to follow are much the same everywhere: don't unwrap,
don't swallow errors, don't narrate changes in comments, no `async void`,
no force unwraps. The agent-rules corpus (62 projects' agent instructions
and 8 anti-slop collections) found that about 40% of the rules about code
can be checked from anvil's facts. The packs check them.

## Goals

- A project checks the common rules with one line of `anvil.toml`.
- A pack is a project's rules as anvil would have them: `.dl` files, each
  saying why it exists and where that comes from, run the same way.
- A project keeps control: any pack rule can be made an error, a warning
  or off.
- Every rule of every pack is shown to find what it says, in a test.
- Turning packs on keeps a check after an edit near what it was.

## Non-goals

- Replacing the compilers' and linters' checks. A pack states what a skill
  asks that `rustc`, clippy's defaults, `tsc` or the C# compiler don't
  check.
- Rules that need types anvil doesn't have (C# overload resolution, Swift
  protocol conformance through inheritance).
- Packs from outside the binary (from a URL or a registry).

## Guide-level explanation

```toml
# anvil.toml
[rules]
packs = ["rust", "structure"]
deny = ["rust/no-unwrap"]          # a warning in the pack; an error here
warn = ["rust/no-wildcard-arm"]
off = ["structure/long-files"]
```

```console
$ anvil rules --packs
-   anti-slop   23 rules  TypeScript: Dillon Mulroy's anti-slop oxlint rules, and its 5 for Effect (off unless turned on).
-   csharp      39 rules  C# and .NET: what the most-used .NET agent skills and slopwatch ask ...
on  rust        47 rules  Rust: what the most-used Rust skills and guidelines ask ...
on  structure    4 rules  Any language: how modules, files and types are laid out ...
-   swift       38 rules  Swift and SwiftUI: ...
-   typescript  31 rules  TypeScript: ...

$ anvil rules
warning  rust/borrowed-params            Borrow the slice, not the container: `&str` over `&String`, `&[T]` over `&Vec<T>`.
off      rust/comment-ai-vocabulary      Comments in plain words, without the vocabulary models reach for.
...
```

Each rule says why it exists and quotes its sources:

```prolog
% <anvil>/packs/csharp/rules/no-sync-over-async.dl
% Await a task; don't block on it with `.Result`, `.Wait()` or `.GetAwaiter().GetResult()`.
%
% Blocking deadlocks where a synchronization context waits for the thread you hold.
% awesome-copilot dotnet-best-practices: "Never block on async code (no `.Result` or
% `.Wait()`)". Aaronontheweb: "Never use `.Wait()`, `.Result`, or
% `.GetAwaiter().GetResult()` in async code".
cs:syntax(_, sync_over_async, File, Line)
```

A pack has three severities. A rule is an error when what it finds is
slop and nothing else (`async void`, `catch {}`, `static mut`, `.only` in
a test). It is a warning when it's a heuristic or a direction a project
adopts over time (function size, `unwrap`, `== null`). It is off when
it's one project's taste (`..Default::default()`, em dashes in comments)
or is noisy without types (`single-implementation-interface` in C#).

`anvil init` writes an `anvil.toml` with the packs of the detected
languages and `structure`. A project that has a lot of violations
accepts them with `anvil baseline`, so the packs hold new code to the
rules from the first turn.

In a Git worktree, interactive `semguard init` offers to run an optional
check before a commit, a push of HEAD, or both. Enter declines. A script
opts in with `--git-hooks`; it is never prompted. Re-running init leaves
the config alone and can install hooks later. They belong to the clone,
not to an agent or to a versioned project setting. Init does not replace
existing hooks or write into a hook manager's directory.

A hook checks the initialized project in the current worktree (including
unstaged edits), not an index or archive without its dependencies
(RFD0015). A push of other objects alone, or a checkout without that
project's config or rules, does not run it. A missing executable is a
visible skip; an installed check's exit status is Git's decision. CI is
the gate for the exact commit being merged.

### What each pack checks

- `rust`: `unwrap`/`expect` and panics outside tests, `dbg!`, `todo!`,
  `print!` in libraries, string and unit errors, `anyhow` in a
  library, `_` match arms, glob imports, `static mut`, `unsafe` without
  a `SAFETY` comment, `mem::forget`, `Box::leak`, `&String` and
  `&Vec<T>` parameters, `bool` parameters, more than 5 parameters,
  `get_` getters, `mod.rs`, `#[allow]` over `#[expect]`, nested
  `if let` over let-chains, public types without `Debug`, and size and
  nesting.
- `typescript`: `any`, `as` casts, `!` assertions, `@ts-ignore`,
  `@ts-nocheck`, `@ts-expect-error` and lint disables without a reason,
  `.only` and `.skip` tests, sleeps in tests, `console` and `debugger`,
  empty `catch`, barrel re-exports, deep package imports, `window`
  globals, hard-coded URLs, `sort()` without a comparator, and type
  guards that don't say `is`.
- `swift`: `!`, `try!`, `as!`, implicitly unwrapped optionals,
  `print`, GCD and semaphores, `Task.detached`, `@unchecked Sendable`,
  `ObservableObject`, `@AppStorage` in an `@Observable`, `AnyView`,
  deprecated SwiftUI modifiers, `PreviewProvider`, `Task` in
  `onAppear`, `Task.sleep(nanoseconds:)`, `swiftlint:disable`, public
  `@State`, swallowed errors, one type per file, and view body size.
- `csharp`: `async void` (but event handlers), sync over async, empty
  and catch-all `catch`, `throw ex;`, `#pragma warning disable`,
  `[SuppressMessage]`, `#nullable disable`, `!`, `== null`, skipped
  tests, `#if false`, delays in tests, `Thread.Sleep`, `ContinueWith`,
  `DateTime.Now`, `new HttpClient()`, `BinaryFormatter`, `lock (this)`,
  `dynamic`, `goto`, `Console`, a public async method without a
  `CancellationToken`, `Test1` names, and Arrange/Act/Assert comments.
- `structure`: module cycles, modules with more than 15 children,
  files past 2,000 lines, and types with more than 40 members.
- Every language pack has the same 11 comment rules: change narration,
  vague TODOs, banners, emoji, empty labels (`// Helpers`), tracker
  links, commented-out code, comments that restate the code, legacy
  scaffolding, AI vocabulary and em dashes (the last two off).

## Reference-level explanation

### Architecture and boundaries

```
packs/<pack>/
  pack.toml        summary, languages, sources, warn, off
  rules/<rule>.dl  one rule each, as a project's .anvil/rules/<rule>.dl
  lib/<pack>.dl    relations its rules share (optional)
  fixture/         a project that breaks each rule (and some ways each leaves alone)
  expected.txt     every `rule file:line` a check of the fixture finds
```

`crates/anvil-check/build.rs` embeds every pack with `include_str!`, so
the binary is the only thing installed and a pack's version is the
binary's. `anvil_check::packs` reads each `pack.toml` (with
`deny_unknown_fields`) and finds packs by name.

### Data model and interfaces

- `[rules] packs` names the packs to check. `deny`, `warn` and `off` name
  rules, a pack's as `<pack>/<rule>`. A rule may be in only one of the
  three lists.
- A rule's severity is the project's if `anvil.toml` names it, else the
  pack's (`warn`, `off`), else an error (`Config::given`, then
  `Manifest::severity`).
- A pack's library is loaded before the project's, for the packs that
  are on. Its relations are prefixed with the pack's name
  (`rust_test_code`, `csharp_test`), so they don't collide with a
  project's own relations.
- A pack's files are named `<anvil>/packs/<pack>/<kind>/<name>.dl` in
  errors and reports, so they can't be taken for a project's files.

### Lifecycle and failure semantics

- A pack `anvil.toml` names that anvil doesn't ship is an error that
  lists the ones it does.
- A `<pack>/<rule>` the pack doesn't have, or whose pack isn't on, is an
  error.
- A pack's rules are planned and cached as a project's are. A rule's
  digest is its source, so a new binary with a changed rule checks
  again what that rule finds.

### Invariants

- Every `warn` and `off` in a `pack.toml` names a rule of the pack
  (`packs::tests`).
- Every rule of a pack finds something in its fixture, and a check of
  the fixture finds exactly `expected.txt`
  (`crates/anvil/tests/packs.rs`). `ANVIL_BLESS=1` rewrites it.
- `anti-slop` is checked against anti-slop's own RuleTester cases
  instead (`crates/anvil/tests/anti_slop.rs`, 424 of 427).

### The facts the packs needed

The skill files named syntax that no fact had. Each is now part of a
file's syntax (RFD0005, RFD0008):

- `ts:syntax(S, Kind, File, Line)`: `non_null_assertion`, `empty_catch`.
- `rust:syntax`: `glob_import`, `static_mut`, `undocumented_unsafe` (an
  `unsafe` block or impl without `SAFETY:` on its line or the one above).
  Rust summary version 7.
- `swift:argument` and `cs:argument(S, Callee, Label, File, Line)`:
  labeled call arguments and C# attribute arguments (`[Fact(Skip =
  ...)]`), on the call's line so rules can join them with `*:call`.
- `swift:syntax`: `unchecked_sendable`, `task_in_on_appear`.
- `cs:syntax`: `rethrow_variable`, `null_equality`, `region`,
  `if_false`, `lock_this`. Sitter summary version 2.

datafox's `min` and `max` fold only integers, so "the first file of a
directory" is written as "a file with no file before it"
(`structure_later`).

### Compatibility and migration

`examples/anti-slop` is now `packs/anti-slop`. A project that pointed
`rules.dir` at it turns it on with `packs = ["anti-slop"]`.
`examples/swift` and `examples/csharp` are gone, replaced by the packs of
the same names. Without `packs` in `anvil.toml`, nothing changes.

### Rollout and validation

Each pack was checked against real projects, with the false positives
read and fixed. Release build, M4 Pro, load average 5 to 8. Medians of
7 runs, with the two configurations alternated. The edit columns time a
check after a one-file edit, with no rules and with the language's pack
and `structure` on.

| project | language | files | violations | edit, no rules | edit, packs |
| --- | --- | --- | --- | --- | --- |
| Alamofire | Swift | 101 | 381 | 0.02 s | 0.05 s |
| swift-nio | Swift | 558 | 1,800 | 0.06 s | 0.14 s |
| Newtonsoft.Json | C# | 951 | 2,586 | 0.08 s | 0.15 s |
| jellyfin | C# | 2,292 | 3,422 | 0.32 s | 0.51 s |
| zod | TypeScript | 524 | 6,235 | 0.02 s | 0.10 s |
| uv | Rust | 762 | 3,230 | 0.14 s | 0.30 s |

Most of the added cost is reading files' syntax, which a check with no
rules skips. On jellyfin, loading the 2,292 files' summaries takes
236 ms, one open per file (RFD0009's future possibility).

The first runs found these false positives, now fixed:

- License headers framed with `//===---===//` (swift-nio's 1,156
  banners). A file's opening comment lines are its header and are left
  alone.
- `#endif // HAVE_DYNAMIC`: an identifier isn't an all-caps banner.
- Doc comments on enum cases (`/// \`PUT\` method.`) counted as
  restating the code. Doc comments are left alone, since documentation
  tools want one on every public item.
- "which was previously lost", "we now issue the call": a comment about
  what the program does at runtime isn't change narration.
- "a PubGrub-compatible wrapper", "the legacy `MAX_PATH` limit": naming
  something legacy isn't keeping legacy code.
- `print` in `main.swift`, `dev/` and benchmark tools; `console.log` in
  `bench/`.
- `async void` handlers whose argument is `EventArgs?` or
  `GenericEventArgs<T>`.
- Module cycles between Swift files and between C# files. A file sees
  its whole module, so only modules and directories count.
- `Date()` in tests.

## Drawbacks

- 182 rules are 182 things to keep true. The fixture tests hold what each
  finds, but not what each misses.
- Rules without types guess. `cancellation-token` can't see an
  interface's implementation, and `no-static-clock` can't see a
  `TimeProvider` adapter that reads `DateTime.UtcNow` on purpose.
- Pack rules are opinions with sources, and some projects disagree with
  them (`no-wildcard-arm` finds 338 in uv). Defaults lean towards
  warnings, and a baseline is the way in.
- `build.rs` reads `../../packs`. The crate builds from the workspace,
  so it can't be published to crates.io as it is.

## Rationale and alternatives

- **Packs as files a project copies** (`examples/`, as before). Copies
  go stale, can't be upgraded, and every project has to find them.
  Embedding makes a new anvil the upgrade.
- **One rule set per language, always on.** Simpler, but a project with
  rules of its own would get hundreds of unasked-for violations on
  upgrade.
- **Generated catalogs (YAML to Datalog).** The rules are short, and a
  `.dl` file with its reasons reads better than a template. A rule
  that's the same in every language (the comment rules) is written once
  per language anyway, since the relations' prefixes differ.

## Prior art

- ESLint shareable configs and clippy's lint groups: named sets, on by
  config, with per-rule overrides.
- slopwatch (SW001 to SW006) and anti-slop: de-slop checks for one
  language each, as linters.
- The agent-rules corpus in ai-research (`personal/anvil/agent-rules-corpus`),
  and this RFD's research (`personal/anvil/built-in-rule-packs`).

## Unresolved questions

- Should a pack rule be able to take options (thresholds like 80 lines,
  15 children) from `anvil.toml`, rather than being copied and changed?
- Should anvil check itself with the `rust` pack? It finds 189 today,
  107 of them `_` arms.

## Future possibilities

- `anvil mcp`: agents ask the running server which packs and rules there
  are, and why.
- Packs for frameworks: React, Effect (anti-slop's 5), SwiftUI split from
  Swift, ASP.NET.
- Type facts (rust-analyzer, Roslyn, SourceKit-LSP) for the rules that
  guess now.
