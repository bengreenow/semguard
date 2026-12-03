# RFD0025 - Rules that find bugs, in every pack

- Feature Name: `rules_that_find_bugs`
- Status: Accepted (by `leostera`, 2026-12-03)
- Author: `leostera`
- Start Date: `2026-12-03`
- Updated: `2026-12-03`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

Every pack grows the rules that find bugs, footguns and agents' leftovers
that a pack's language can show in its syntax or its graph. Most of these
rules need nothing new from extraction. Three small facts are added for
the rest: the lines of a multi-line leaf, the shape of a node, and the CI
directories a walk used to skip. A family of universal rules (the same code
on both sides of `==`, `x = x`, a condition tested twice) is written once
and put into every pack. SQL gains a pack for each dialect. `structure`
gains `layer-order`, which reads the layers each project declares. The
catalog of rules, and the research behind it, is in the `ai-research`
repository (`personal/anvil/rule-pack-expansion`).

## Motivation

The 45 packs added since RFD0016 have 3 to 9 rules of their own, and all
of them warn. Most of those rules flag debug output or escape hatches: few
are bugs a check should fail on. Research across each language's incumbent
linter and its agents' instructions found 255 candidates. A probe wrote 17
of them, in 10 languages, as `.dl` files. Each found its target with the
facts semguard has today, except for two cases:

- A GitHub workflow's `run: |` script is a block scalar spanning several
  lines. `L:text` holds only text that fits on one line, so
  `${{ github.head_ref }}` written inside it can't be seen.
- `L:text` holds only leaves' text. So `a.x == a.x`, or the same compound
  condition in two branches of one `if`, can't be compared.

On top of that, the walk skipped every hidden name, so `.github/workflows`
was never read.

## Decisions

1. **Good defaults are on in every pack.** A rule that finds a bug ships on
   even where the language's incumbent also checks it (staticcheck's
   `SA4000` for Go, Ruff's defaults for Python). RFD0016's bar still holds:
   a rule ships when it's as good as the incumbent on a real project.
2. **What a check fails on is an error.** A rule is an error when it finds
   a bug that can be proved from what's written and that has almost no
   legitimate use: `= NULL`, `x = x`, `if (x = y)`, TLS verification
   turned off, shell commands built from strings, test code reachable from
   production. A rule is a warning when its pattern is usually wrong but
   sometimes deliberate. It's off when it's a matter of taste.
3. **The universal family** is generated into each pack, as the comment
   rules are (`scripts/comment-rules.ts`). Each rule reads the kinds and
   fields grammars name alike (`left` and `right`, `condition`,
   `consequence` and `alternative`), matched by pattern in Datalog, so
   one rule serves every grammar that has them and extraction stays
   rule-agnostic (RFD0018, RFD0023).
4. **SQL dialects are packs over one language.** A `.sql` file doesn't say
   its dialect, and tree-sitter-sequel parses both dialects. So `sql`
   holds the rules true in every dialect, and `sql-postgres` and
   `sql-tsql` hold the rest: Squawk's migration rules for Postgres,
   `NOLOCK` for T-SQL. `semguard init` turns on the dialect pack when the
   project says which dialect it uses.
5. **`structure/layer-order` reads each project's layers.** A project
   writes `structure_layer("<module>", <rank>).` in its own library,
   `.semguard/lib/*.dl`. The rule then finds each `ref` from a module to
   one in a higher layer. A project that declares no layers gets no
   findings. A pack names such a relation in its `pack.toml`
   (`expects = ["structure_layer/2"]`), so its rules can read it before the
   project writes any facts of it.
6. **A rule that makes an incumbent's check reads the project's directives
   to it.** A project that runs ShellCheck has said which findings it
   looked at and kept, with `# shellcheck disable=SC2155` above a command
   or a script. The bash rule that makes SC2155 leaves those alone too,
   read as ShellCheck reads them, so adopting semguard doesn't ask again
   what the project already answered. The directive is a comment, read
   from the facts like any other (RFD0018).

## The facts added

- `L:text_line(Id, Line, Text)`: each non-blank line of a leaf that spans
  several lines, with the line's number in the file. Like `L:text`, a line
  is trimmed of trailing whitespace; it's kept up to 1,000 bytes, where
  `L:text` keeps 200, since a script's line is longer than a name
  (workerd's release workflow pastes `${{ inputs.patch }}` past byte 200).
  This covers YAML block scalars, heredocs and multi-line strings.
- `L:shape(Id, Shape)`: a 64-bit number made from a node's kind and, in
  order, its children's shapes. A leaf's shape is made from its kind and
  text, trailing spaces included (`" "` isn't `"  "`). So is the text a
  grammar leaves between a node's children: an operator it doesn't name,
  a string's text between its escapes. Two nodes with the same shape are
  the same code as written, whatever the spacing between their tokens.
  Shapes are only compared within one file.
- The walk reads `.github`, `.gitlab`, `.gitlab-ci.yml`, `.circleci`,
  `.buildkite`, `.forgejo` and `.gitea`
  (`semguard_cache::walk::READ_HIDDEN`): these hold a project's
  pipelines. Every other hidden name is still skipped.

The two relations are emitted by the tree-sitter frontend, which most
languages use. Python's, the native frontends' and Datalog's declare them
and will emit them as their packs need them. Rust's and TypeScript's
richer facts already answer these questions.

## The universal family

`scripts/universal-rules.ts` writes each rule into every pack whose
grammar names what the rule reads:

| rule | finds | default |
| --- | --- | --- |
| `identical-operands` | the same code on both sides of `==`, `&&` or `-` | error |
| `self-assignment` | `x = x` | error |
| `duplicate-condition` | a condition tested twice in one `if` chain | error |
| `assignment-in-condition` | `if (x = y)` | error; off in PHP, which writes `if ($x = f())` |
| `identical-branches` | both branches of an `if` or a `?:` the same code | warning |
| `stray-semicolon` | `while (x); { ... }` | error |
| `unreachable-code` | a statement right after `return`, `break` or `throw` | error |
| `duplicate-map-key` | a key written twice in one literal | error |
| `constant-condition` | `if (true)`, `while (false)` | off |
| `invisible-unicode` | bidirectional controls and zero-width characters | error |
| `hardcoded-secret` | keys in their issuers' formats, a PEM private key with its body | error |

None reads a file a tool wrote (its header says `DO NOT EDIT` or
`Generated by`), or code the parser couldn't read. Real code set the
defaults: both branches the same is often written on purpose, to keep two
cases apart, and nearly every `if (false)` is (D checks code compiles with
it, and JavaCC writes `if (true) return`).

## Cost

Both relations are small facts: they are built only for a file being
checked, and never kept on disk (RFD0024). A shape is one row per node,
about as many rows as `L:parent` has, and no extra pass over the tree.
`L:text_line` has a row only for the lines of multi-line leaves.

## Execution

The work is divided by directory, so each lane touches its own files:

- extraction, the universal family, `structure`, `sql` and its dialects,
  `yaml`, `json`, `toml`, `bash`, `zsh` and `make`;
- the other Wave 1 languages (Go, C, C++, Java, Kotlin, PHP, Ruby,
  TypeScript, Python), then Wave 2.

Each rule lands with its fixture and `expected.txt`. Its measurement
against the incumbent follows, one real project per language, as RFD0016
asks.
