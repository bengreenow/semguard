# anvil's rule language

A rule is a Datalog program (datafox's dialect) in `.anvil/rules/<rule>.dl`. Every answer
to its query is a violation. `anvil.relations()` lists the facts a rule can read.
`anvil.query(source)` runs a draft rule without writing it, and `anvil.facts(file)` shows a
file's facts.

## A rule file

```prolog
% Only `config` reads environment variables.
%
% Configuration read in one place is configuration a reader can find.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")
```

- The leading `%` comment is the rule's doc. Its first paragraph is the summary that a
  check prints, and the rest is why the rule exists, which agents are shown.
- Then come the rule's own facts and rules, each ending with `.`. The query comes
  **last**, with no `.`.
- A query that binds `File` and `Line` says where each violation is. The rule's other
  variables are printed with it.
- Several queries go one after another, separated by `;`. Each one's answers are
  violations.

## Terms

- Variables start with an uppercase letter: `From`, `File`. `_` matches anything and binds
  nothing.
- Constants: strings `"app::config"`, integers `80`, and bare lowercase words, which are
  strings too: `module`, `call`.
- `%` starts a comment that runs to the end of the line.

## Clauses

- `rel(A, B)`: a fact of `rel`, anvil's or one the rule or library defines.
- `!rel(A, B)`: no such fact. Every variable in it must be bound by a clause before it.
- Comparisons, of bound values: `=`, `!=`, `<`, `<=`, `>`, `>=`. `=` compares but doesn't
  bind, so bind both sides first. Integers can be added, subtracted, multiplied and
  divided inside a comparison: `(Above + 1) = Line`.
- String tests, with both arguments bound: `startsWith(S, "x")`, `endsWith`, `contains`,
  `matchesRegex(S, "^get_")`, and their negations `notStartsWith`, `notEndsWith`,
  `notContains`, `notMatchesRegex`. Write `notMatchesRegex(...)`, not
  `!matchesRegex(...)`. A regex takes a single backslash (`"\d+"`) and Rust's syntax:
  `(?i)` for case-insensitive.

## Rules of the rule's own

```prolog
% Nothing refers to a layer above its own.
layer("app::http", 3).
layer("app::domain", 2).
in_layer(S, L) :- layer(M, L), within(S, M).
ref(From, To, _, File, Line), in_layer(From, A), in_layer(To, B), A < B
```

- `head(X, Y) :- body.` derives facts. Rules can be recursive.
- Aggregates go in a head: `count(X)`, `sum(N)`, `min(N)`, `max(N)`. `sum`, `min` and
  `max` take integers. `count` counts distinct values.

```prolog
% A module holds at most 15 modules.
children(M, count(C)) :- parent(C, M), symbol(M, module, _), symbol(C, module, _).
children(M, N), N > 15, defined_at(M, File, Line)
```

- A rule can't define one of anvil's relations, or one the library defines.
- Negation must be stratified: nothing may depend on its own negation.

## The library

`.anvil/lib/*.dl` holds the facts and rules every rule shares (`layer`, `in_layer`). It
has no queries. A pack's library names its relations after the pack (`rust_test_code`).

## One file, or the project

A rule that reads a language's syntax (`ts:expr`, `swift:syntax`, `rust:comment`, ...: the
`syntax` of `anvil.relations()` says which are) is checked one file at a time, and only files that
changed are checked again. It can read only that language's syntax, and of the core
relations only the ones a file has of itself: `symbol`, `parent`, `module_of`,
`defined_at`. A rule that reads `ref`, `dep` or `within` is checked over the project, and
can't read a file's syntax.

## Base revisions

`anvil check --base main` gives rules a base revision's facts as `base:` relations
(`base:ref`, `base:symbol`, ...), so a rule can ask what's new:

```prolog
% No new callers of `legacy`.
ref(From, To, call, File, Line), startsWith(To, "app::legacy"),
!base:ref(From, To, call, _, _)
```

## Severity and packs

`anvil.toml`'s `[rules]` names rules that are errors (`deny`), warnings (`warn`) or not run
(`off`). Any other rule is an error. `packs = ["rust"]` turns on the rules anvil ships,
named `<pack>/<rule>`. `anvil baseline` accepts what a check finds now, so only new
violations fail.
