# RFD0005 - Syntax facts, checked one file at a time

- Feature Name: `syntax_per_file`
- Status: Accepted (by `leostera`, 2026-11-25, "syntax shouldn't be joined across files anyway… the only important thing for joins is cross-file stuff")
- Author: `leostera`
- Start Date: `2026-11-25`
- Updated: `2026-11-25`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil's TypeScript facts (RFD0004) are a project's graph: its
declarations, references, imports and the edges they lift to. Rules
about how code is written, like anti-slop's oxlint rules, need more:
expressions, bindings, functions, types and statements. This RFD:

1. adds those **syntax facts** (`ts:expr`, `ts:binding`, `ts:function`,
   `ts:type`, `ts:statement`, `ts:identifier`, `ts:repeated`, …);
2. checks a rule that reads them **one file at a time**: each file is
   extracted with its syntax, the rule runs over that file's facts
   alone, and the syntax is dropped;
3. **keeps what such a rule finds** in the fact database, with the
   file's facts, keyed by the rule, so an unchanged file isn't checked
   again;
4. leaves the graph facts project-wide, as they are: they're what rules
   join across files.

Ported this way, anti-slop's 23 rules find exactly what anti-slop finds,
on its own test cases and on two real repositories. On one of 30,000
files the check takes 15 s from nothing, where oxlint takes 29 s, and
3 s from the database.

## Motivation

anvil's first syntax facts went where every other fact goes: into the
project's facts, then the database, joined by rules across the whole
project. On `fe/stratus` (30,064 TypeScript files) that made 38.5M
facts, against 6M without syntax. A check from nothing took 37 s and
15.1 GB, against oxlint's 29 s and 1.1 GB. From the database, checking
one rule took 71 s, because every rule was evaluated over the whole
project again.

Joins across files were never needed. A syntax fact means something only
in its file, and anti-slop's rules, like every linter's, look at one
file at a time. What rules join across files is the graph: who calls
whom, what imports what, cycles, fan-in, layering. Making every syntax
rule pay for a project-wide evaluation is the wrong trade.

## Goals

- A rule over syntax reads as what it checks, and runs as fast as
  oxlint or faster.
- Syntax facts never reach the database, and never cost anything when
  no rule reads them.
- After an edit, only the changed files are checked again.
- A check with a database finds what a check from nothing finds, and
  both find what anti-slop finds.

## Non-goals

- Joining one file's syntax with another's. A rule that needs another
  file's types or signatures waits for interface facts (Future
  possibilities).
- Type-aware rules (oxlint's tsgolint ones). anvil has no TypeScript
  type checker.
- Fixes. anti-slop removes blank lines; anvil only reports.

## Guide-level explanation

A rule that reads a file's syntax is written like any other rule:

```prolog
% No "shape" in symbol names.
ts:identifier(Name, Role, File, Line), Role != member, matchesRegex(Name, "(?i)shape")
```

anvil sees that it reads syntax (`ts:identifier`), so it checks the rule one
file at a time. It extracts each file with its syntax, evaluates the
rule and the library over that file's facts, keeps what the rule finds,
and drops the syntax. The next check reads what was kept for the files
that didn't change, and checks only those that did.

Such a rule may read any `ts:` relation and the core relations a file
has of itself (`symbol`, `parent`, `within`, `module_of`, `defined_at`,
`ref`, `dep`), all of that file alone. A relation that only the whole
project has (`fan_in`, `scc`, `scc_member`, `rust:*`, `cargo:*`) is an
error:

```
reads a file's syntax (`ts:expr`), so it's checked one file at a time, and `fan_in`,
which is the project's: a rule reads one file, or the project
```

Syntax isn't kept, so `anvil facts` doesn't print it. Name a file to
see its syntax, extracted on the spot:

```sh
anvil facts --file src/main.ts ts:expr
anvil query 'ts:expr(E, _, call, Text, File, Line)'   # file by file, not kept
```

`examples/anti-slop` (now `packs/anti-slop`, RFD0010) ports dmmulroy's anti-slop this way.

## Reference-level explanation

### Locating a finding

A finding's identity is not its address. Rules and baselines still use
query bindings; moving the same code does not by itself introduce a
finding. For display, use the range of the subject that supplied the
reported file and line. Never decode an ID or search a line for code
that looks similar: two adjacent calls may have identical spelling.

For TypeScript and JavaScript, `ts:source_span(Relation, Id, Start, End)`
records the parser's half-open byte range for a written expression,
statement, binding, function, type or comment. A direct positive atom
that binds this subject and `File, Line` identifies its range.
`ts:node` with `ts:file(File)` can use its existing `ts:node_span`.
If the query projects away the subject, names conflicting subjects, or
has no unique matching range, the report keeps the line alone.

Convert offsets in the checked text, before dropping a file's syntax.
Keep the resulting range and short, single-line excerpt with the answer.
Lines and UTF-16 columns are one-based with an exclusive end; subtract
one from the four coordinates for an LSP client using UTF-16. Excerpts
may be truncated or escaped and are not replacement text. Streamed,
cached, and JSON reports describe the same snapshot.

### The syntax facts (anvil-ts)

A file's syntax is extracted only when a running rule reads one of the
`SYNTAX` relations, and in the same walk as the rest of the file:

- expressions: `ts:expr(E, Within, Kind, Text, File, Line)`,
  `ts:operand`, `ts:argument`, `ts:names`, `ts:property`, `ts:spread`,
  `ts:expr_type`, `ts:comment_before`, `ts:assigned`, `ts:return`,
  `ts:switch`;
- bindings and functions: `ts:binding(B, In, Kind, Name, File, Line)`,
  `ts:binding_type`, `ts:binding_init`, `ts:destructures`,
  `ts:function(F, In, Kind, File, Line)`, `ts:param(F, I, B)`,
  `ts:rest_param`, `ts:this_param`, `ts:returns`;
- types: `ts:type(T, Kind, Name, File, Line)`, `ts:type_part`,
  `ts:type_member`, `ts:type_index`, `ts:type_names`, `ts:alias`,
  `ts:type_param`, `ts:type_bound`, `ts:type_default`,
  `ts:type_extends`, `ts:expands`, `ts:expanded`;
- statements: `ts:statement(S, List, Kind, File, Line)`,
  `ts:next_statement(A, B, blank|none)`, `ts:exported`, `ts:multiline`,
  `ts:documented`, `ts:block_like`;
- `ts:identifier(Name, Role, File, Line)`, and `ts:repeated(X, Key)`:
  expressions, or composite types, written the same way (types compared
  without whitespace).

datafox has no arithmetic, so the facts state what rules would otherwise
compute: the next statement and whether a blank line comes between,
where a value is written again.

A thing with no name of its own is named after its owner, with a letter
for its kind and its place among the owner's others of that kind:
`src/a.ts#load~e3` is `load`'s fourth expression. An edit renames only
what's in the declaration it touches. A second binding or declaration of
the same name gets `'2`, `'3`, and so on.

### Which rules are checked per file (anvil-check)

`Rule.scope` is `Scope::File` when the rule reads a `SYNTAX` relation,
directly or through the library, and `Scope::Project` otherwise. Reading
syntax together with a relation that isn't `of_a_file` is a load error.

Each rule's key is the digest of its name, its source, the library's
source and the extractor's version. A key changes whenever anything that
could change what the rule finds changes.

### Checking a file

`FileChecks` holds the per-file rules and the library. For each file, in
parallel:

1. extract its facts, with syntax if any file rule runs;
2. evaluate the library, then each file rule, over that file's facts
   (an in-memory `Store`);
3. drop the syntax relations (`FactSet::retain`) and pass the rest on,
   to the database or to the project's facts.

Every file is evaluated in one datafox environment with a planning
cache, so each rule body is planned once for all 30,000 files, without
the store's estimates. A plan made from one file's sizes would be wrong
for the next file.

### What's kept (anvil-store)

Schema version 6 adds:

```sql
CREATE TABLE kept (source INTEGER NOT NULL, key TEXT NOT NULL, value BLOB NOT NULL,
                   PRIMARY KEY (source, key)) WITHOUT ROWID;
```

- `value` is a file's answers to one rule (bindings and site), encoded
  with postcard. It's empty when the rule found nothing, which still
  records that the file was checked.
- A row goes with its source: replacing or removing a file's facts
  deletes what was kept of it, and so does emptying the database.
- `lacking(keys)` lists the sources missing any key. One grouped pass
  over `kept` answers it, not a lookup per source and key.
- The `checked` meta key is the digest of the current keys. When it
  changes (a rule was added, edited or removed), rows under other keys
  are forgotten.

### The sync

`typescript::sync` now also takes the checks.

- A changed file is extracted, checked, and written with what was found,
  in one transaction.
- A file whose facts are current but which lacks a key is extracted for
  its checks alone, and its facts aren't written again. This happens
  when a rule is added.
- If a rule fails on a file, the transaction is abandoned, and the
  rule's error is reported, not the store's.

Syntax is no longer part of the extraction's key. Adding or removing a
syntax rule doesn't extract the graph again.

Without a cache (`--no-cache`), files are checked the same way and
nothing is kept.

### The report

The project rules run at once over facts in memory (`19ebab0`), so
`evaluate` is one stage: their wall time. Each rule's own time is in the
report's `rules_ms` (`by_rule`), and those times overlap.

What the file rules find joins the project rules' violations, and is
sorted with them. `rules_ms` gains `files.library` and `files.<rule>`:
CPU time summed over the files checked, so zero when everything was
kept.

### Invariants

- Syntax facts never reach the database or the project's facts.
- What's kept of a file was found in that file's current facts, by the
  current rules, under the current extractor. It's deleted with the
  file's facts, and forgotten when its key isn't current.
- A check from the database finds what a check from nothing finds: the
  same rules over the same per-file facts.

### As built

datafox:

- `4dca0f7`: a recursive round starts from its new tuples when there
  are fewer of them than the body's first atom matches.
- `7ae1380`: the default prelude is built once and shared. Building one
  per client was 20% of the per-file time.
- `f480141`: `evaluate_in` evaluates in a caller's environment, so
  planning is cached across stores, and the planning cache sits behind a
  read-write lock.
- `4faac68`: a builtin is ordered as soon as its variables are bound.
  It used to wait behind any atom with more bound variables.

anvil: `Scope`, `FileChecks` (`anvil-check/src/files.rs`), the `kept`
table, `anvil facts --file`, and `anvil query` over syntax.

The anti-slop pack (`examples/anti-slop`, now `packs/anti-slop`), checked with
`crates/anvil/tests/anti_slop.rs`:

- 424 of anti-slop's 427 RuleTester cases agree. The other three are
  about fixes.
- `artifacts` (558 files): 15,541 places, all the same as anti-slop's.
- `fe/stratus` (30,064 files): 210,540 places, all the same as
  anti-slop's.
- The comparison counts distinct (rule, file, line) places, against
  oxlint 1.78.0 on copies with the disable comments removed.

Measured on an Apple M4 Pro (12 cores, 48 GB) under load (load average
5 to 9), so the numbers are rough. oxlint runs the anti-slop plugin; anvil runs the
whole pack.

| project | check | before | per file | oxlint |
| --- | --- | --- | --- | --- |
| artifacts | from nothing | 2.66 s, 719 MB | 0.65 to 1.7 s, 150 to 180 MB | 2.15 s |
| artifacts | database, first | | 1.21 s, 23 MB database | |
| artifacts | database, nothing changed | | 0.20 s | |
| stratus | from nothing | 37.4 s, 15.1 GB | 14.9 s, 2.3 GB | 28.8 s, 1.1 GB |
| stratus | database, first | | 34.7 s, 662 MB database | |
| stratus | database, one rule | 71 s | | |
| stratus | database, nothing changed | | 2.97 s | |
| stratus | database, one file edited | | 3.97 s | |

On stratus with the database:

- With nothing changed, the sync takes 0.65 s and the one project rule
  (`no-service-constructor-imports`) 0.6 s.
- After the edit, the sync takes 1.1 s. Most of the rest is writing
  217,163 violations as JSON.
- The first check spends 15 s more than a check from nothing, writing
  the 6M graph facts to SQLite.

## Drawbacks

- A rule can't follow a value into another file. That's anti-slop's
  model too, but a rule about an imported function's signature needs
  interface facts first.
- `anvil query` over syntax extracts every file each time: about 15 s
  on stratus. Its answers aren't kept, so ad hoc queries don't pile up
  rows.
- A file lacking any rule's key is checked by every file rule. Adding
  one rule checks every file with all of them.
- Each (file, rule) pair is a row, even when the rule found nothing:
  660,000 rows on stratus.
- The library is evaluated once per file, so its derived relations are
  computed 30,000 times, which is most of the per-file CPU
  (`files.library`).

## Rationale and alternatives

### Proposed design

The graph needs the whole project; a file's syntax needs only the file.
Splitting the two lets each be evaluated where it's cheap: syntax in
parallel, a file at a time, in a small store that fits in cache, and
the graph once, with indexes. Keeping only what was found makes the
database grow with violations rather than syntax.

### Other alternatives considered

- **Keep the syntax in the database** (what came first): 38.5M facts,
  15 GB from nothing, and 71 s to check one rule from the database.
- **Intern every string once per check**, with datafox values as ids:
  less memory and cheaper comparisons, but it leaves the project-wide
  joins in place. It's still worth doing, after this.
- **Plan in-memory bodies with the store's estimates**: a plan that put
  a join on a bound but unknown value first ran for 400 s and reached
  92 GB. Rejected.
- **Keep each file's answers as one row**, not one per rule: fewer rows,
  but adding a rule would rewrite every file's row.

## Prior art

- ESLint's and oxlint's rules see one file, and ESLint's `--cache` keys
  a file's results by its content and the configuration. That's the
  model here, with Datalog for rules.
- OCaml's `.ml`/`.cmi` split: a module is checked against its imports'
  interfaces, not their implementations. That's the model for interface
  facts.
- Glean (Meta) keeps facts per file unit and derives across them.
  CodeQL extracts a whole-program database and joins everything, which
  is what this RFD moves syntax away from.
- Semgrep's rules are per file, with cross-file analysis as a separate
  mode.

## Unresolved questions

- Should a file that lacks one key be checked by the missing rules
  only?
- Should a library relation that reads no syntax be evaluated once for
  the project rather than once per file?

## Future possibilities

- **Interface facts**: a module's exported signatures and alias
  expansions, readable by per-file rules. A file's key would then add
  the interface digests of what it imports.
- A per-file rule that publishes a summary relation into the graph, for
  project rules to join.
- Interned values in datafox, and one copy of the facts in memory.
