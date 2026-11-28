# RFD0017 - Rust: as good as Clippy, and what Clippy can't see

- Feature Name: `rust_depth`
- Status: Accepted (by `leostera`, 2026-11-28, "lets really dig deep on Rust support first", after "it's very important we only implement things where we can do a better or as good a job as the incumbent tool for that language")
- Author: `leostera`
- Start Date: `2026-11-28`
- Updated: `2026-11-28`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

The Rust pack is held to RFD0016's bar: a rule Clippy also has ships only if
anvil does that job as well, measured on a real project. Measured on
ripgrep, five rules weren't, and are fixed or dropped. The pack also gains
four rules about how Rust code is shaped, which Clippy doesn't check:
free functions that want to be methods, unnamed tuples, swappable primitive
arguments, and kinds held as strings.

## Motivation

About half the Rust pack's rules have a Clippy lint that checks the same
thing, with rustc's types. A project that runs Clippy gets nothing from
anvil's copy unless it finds as much, and no more noise. Where anvil is
ahead is what a file-at-a-time, crate-at-a-time linter can't see: the
whole workspace's graph, the code `cfg` turns off, and the shape of types
across it. That's where the pack should grow.

## Clippy's lints against the pack's

ripgrep (`4a51093`), with clippy 0.1.100 and each counterpart lint on
(`bench/incumbents/rust-clippy-lints.txt`), its thresholds set to the
rule's (`rust-clippy.toml`), compared by file and line outside tests, or by
function for sizes (`rust-compare.py`):

| rule | anvil | clippy | verdict |
| --- | --- | --- | --- |
| no-unwrap | 71 | unwrap_used: 67 | As good. The same 64, the rest a chain's start line against its `.unwrap()` line; anvil also reads code behind the `pcre2` feature, which clippy didn't build. |
| no-panic-in-library | 3 | panic: 3 | The same. |
| no-process-exit, no-print-in-library | 0, 0 | exit: 4, print_*: 0 | By design: clippy's 4 are in the `rg` binary, where exiting is its job. anvil knows a crate's target; a clippy lint doesn't. |
| undocumented-unsafe | 0 | undocumented_unsafe_blocks: 0 | Fixed. anvil read only the line above `unsafe` and flagged 4 with a `SAFETY:` comment over two lines. It now reads the whole comment above, as clippy does. |
| no-wildcard-arm | 33 | wildcard_enum_match_arm, match_wildcard_for_single_variants: 33 | As good, after fixes: a catch-all binding (`err => err`) is one, a literal inside a variant (`Some(b'/')`) or a tuple's or slice's match needs its `_`. The same 30; 3 each way would need an enum's variants to tell apart (below). |
| no-glob-import | 30 | wildcard_imports, enum_glob_use: 30 | The same. |
| too-many-params | 1 | too_many_arguments: 1 | The same. |
| function-size | 8 | too_many_lines: 7 | Fixed. anvil counted comments and blank lines; `rust:code_lines` counts as clippy does. The one more is 82 lines by anvil's count. |
| expect-over-allow | 7 | allow_attributes: 6 | The same items; anvil reports the item's line, clippy the attribute's. |
| no-ref-binding | 264 | ref_patterns: 194 | Better: the same 194, and `ref mut`, which the rule's source asks too and clippy leaves, and code clippy didn't build. |
| no-mod-rs, public-types-are-debug | 5, 3 | mod_module_files, missing_debug_implementations: 5, 3 | The same. |
| no-bool-params | 6 | fn_params_excessive_bools: 0 | Fixed: it flagged 79, most of them a builder's setter (`.case_insensitive(true)`), whose one argument is the flag it's named for. It now flags a `bool` among other arguments (`matched(path, true)`). clippy has no counterpart under three. |
| deep-nesting | 5 functions | excessive_nesting: 60 | Not the same measure: clippy counts every block, a function's own, an `unsafe` one, a closure's; anvil counts branches and loops. |
| let-chains | 1 | collapsible_if: 23 | Dropped: clippy's finds every `if` that could join the one around it, `if let` or not. |

## New rules

Each is a warning, measured on anvil, ripgrep, uv and nushell:

- **functions-become-methods.** Three or more free functions in one module
  that take `&mut` of one of their crate's types (leostera: "we want to move
  them to become methods of the struct"). anvil: 2 modules (`Blocks`, 5
  functions; `Expansions`, 3); uv: 5 (`LockWriter`, 11); nushell: 17
  (`BlockBuilder`, 12 in one module). A type of another crate can't take
  inherent methods there, so nushell's 24 functions over `nu_protocol`'s
  `StateWorkingSet` are left alone.
- **no-tuples.** A tuple type in a field, parameter or return type, and a
  tuple struct or variant of two or more fields (leostera: "name our tuples
  as structs"). Fields, parameters, returns, positional types: ripgrep 5, 3,
  27, 4; uv 44, 79, 221, 280; nushell 72, 120, 312, 133. A trait impl's
  signature is the trait's, and a closure's or function pointer's
  parameters aren't a tuple. It replaces anvil's own `tuple-returns` and
  `positional-records`.
- **newtype-primitives.** A public function taking two arguments of one
  primitive type (`new(major: u8, minor: u8, patch: u8)`): ripgrep 5, uv 62,
  nushell 83.
- **stringly-typed-kinds.** A `kind`, `status`, `state`, `mode`, `level`,
  `role` or `category` field held as a string: anvil 3, uv 5, nushell 9.

Two candidates were measured and not shipped: the same three parameters in
several functions (7,312 on uv, nearly all the unused `_printer`, `_dry_run`
of its commands), and `Option<bool>` (80 on uv, nearly all clap's and
serde's unset-or-set flags, where it's the idiom).

## Unresolved questions

- **An enum's variants.** Whether a `_` covers a variant no arm names is a
  question of the enum's variants, which the graph has for the workspace's
  enums. Recording each match's arms and answering it in the rule would close
  the last 3 each way against clippy.
- **anvil's own code.** The new rules find 97 places in anvil, 65 of them
  tuples. They're warnings until anvil is rewritten to keep them.
- **A second project** for the audit, larger than ripgrep: uv on mac_studio.
