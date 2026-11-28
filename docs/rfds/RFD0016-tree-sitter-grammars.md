# RFD0016 - Every tree-sitter grammar, one crate each

- Feature Name: `tree_sitter_grammars`
- Status: Accepted (by `leostera`, 2026-11-27, "can we list an add support for all the tree-sitter grammars we can find ? one by one", then "we still want separate anvil-lang-{lang} crates so each language crate can have more specific logic if needed per language ecosystem")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil reads every programming language with a tree-sitter grammar that builds
against its tree-sitter (0.25). Each language is its own crate,
`anvil-lang-<lang>`, as Swift's, C#'s and Python's are (RFD0014). A crate says
what is particular to its language and ecosystem: its grammar, its files, how
its packages are laid out, what its imports name, and what its syntax rules
care about. A shared frontend in `anvil-lang` turns that into the same graph
and per-file facts the other languages have.

A language crate can start as a few queries and grow its own logic where its
ecosystem needs it: Go's packages are directories named by `go.mod`, Java's
are named by `package` lines, Ruby's `require_relative` names a file.

## Motivation

anvil reads five languages. An agent works in many more, and a rule about the
whole program (module cycles, layers, what a function reaches) or about
comments (narrated changes, restated code, vague TODOs) means the same thing
in all of them. Adding a language has meant 600 to 800 lines of hand-written
extraction (Swift, C#) and edits to seven places in `anvil-check`. That
doesn't scale to dozens of languages.

Most of a summary can be read from a grammar's queries. A grammar's
`queries/tags.scm` marks definitions and references, as GitHub's code
navigation reads them: `@definition.function`, `@definition.class`,
`@reference.call`, each with its `@name`. The rest is small and per
language: what its imports look like, which nodes are comments, which nest
control flow.

## The list

The survey is in the research repository
(`personal/anvil/tree-sitter-grammars`). It found:

- 422 crates named `tree-sitter-*`, and 333 grammars once tooling crates,
  crates with fewer than 2,000 downloads and duplicates per repository are
  dropped;
- 215 of the 333 that build with tree-sitter 0.25;
- 99 programming languages anvil doesn't read yet, 89 data, configuration,
  markup or template formats, 6 anvil reads already, and 21 alternatives and
  dialects;
- `tags.scm` shipped by 66 of the 215.

Languages are added one at a time, most used first: Go, Java, C++, C, Ruby,
PHP, Scala, Lua, Bash, PowerShell, Elixir, Haskell, Kotlin, Nix, Solidity,
Zig, R, Dart, OCaml, Objective-C, Julia, Erlang, and on down the list.
Formats without a program's structure (JSON, YAML, Markdown) come after the
programming languages, if at all: a rule has little to say about their graph.

## Design

### A language crate

`anvil-lang-<lang>` implements `anvil_lang::grammar::Grammar`. It provides:

- **Its grammar,** from the grammar's crate (`tree_sitter_go::LANGUAGE`).
- **Its files and where it lives:** extensions, directories that only hold
  what's built or fetched (`vendor`, `_build`), and the manifests that say a
  project is written in it (`go.mod`), for `anvil init` and detection.
- **Its queries,** in `queries/` in the crate:
  - `tags.scm`, its definitions and references, with tags' captures. It
    starts from the grammar's own where there is one, and is anvil's where
    there isn't or where the grammar's misses what rules need.
  - `imports.scm`, what its imports name: `@import.path`, and
    `@import.alias` where an import binds a name.
  - `sites.scm` (optional): the patterns its pack's syntax rules name, each
    capture a kind of its `<prefix>:syntax`: `@site.panic`.
- **Its comments and nesting:** the node kinds that are comments, and those
  that nest control flow, for `<prefix>:nesting`.
- **Its units:** what holds its files (a package, a module, a namespace), as
  its ecosystem lays them out. The crate's `unit` function is plain code, not
  configuration, so a language can read its manifests (`go.mod`'s module
  path, a `package` line) to name them.
- **What its units and files are,** for the shared scopes
  (`anvil_lang::units::Units`): a `package` or a `module`, and whether a
  file sees its whole unit or only what it imports.
- **Its version:** bumped whenever what it extracts changes, as every
  frontend's is.

### The shared frontend

`anvil_lang::grammar` implements `Frontend` for any `Grammar`. It parses a
file once and runs its queries over the tree:

- **Declarations** are the `@definition.*` captures. Each is written in the
  nearest definition around it; a `function` in a type is a `method`. A
  declaration's lines are its node's, and its nesting is how deep the
  language's nesting nodes go in it, not counting declarations inside it.
- **References** are the `@reference.*` captures. A call whose callee is a
  member of a value (`user.save()`) is a call of a method by its name, as
  Rust's, Swift's and Python's are. Any other call is of its name, looked up
  in scope.
- **Imports** are `imports.scm`'s captures, with the path split at the
  language's separators.
- **Comments** are the comment nodes, with the text and lead-in code every
  language has (RFD0006). Doc comments are known by the language's markers.
- **Sites** are `sites.scm`'s captures.

The shared scopes look a name up as most languages with packages do: in the
file's own unit, then in the units its imports name, then by a unit's name
(`fmt.Println`, `App.User`). An import names a unit whose path, or whose
name, its path ends with. These are `anvil_lang::units::UnitScopes`, which
Swift's frontend uses too: they replaced its own copy of the same lookup. A
crate whose language doesn't look names up this way writes its own `Scopes`
(RFD0014) and its own `Frontend`, as Rust and Python do.

Every language gets the core relations (`symbol`, `parent`, `within`, `ref`,
`dep`, cycles) and its own per-file syntax relations from
`syntax_relations!` (`go:comment`, `go:nesting`, `go:call`, `go:syntax`).
The structure pack works on every language as it is.

### Packs

Each language gets a pack, `packs/<lang>`, with the comment rules every
language pack has (narrated changes, restated code, vague TODOs, banners,
emoji, empty labels, tracker links, commented-out code, legacy scaffolding,
AI vocabulary, em dashes). They are written once and stamped out per
language, so they don't drift. A language's own rules come from what its
community's linters and agent skill files ask, as the other packs' do.

### anvil-check

A grammar is named once, in `each_grammar!` in `anvil-check`'s `grammars`
module: its variant, frontend, id, name, feature and manifests. Two modules
make what they need of the list, so neither depends on the other's
neighbours:

- `grammars` makes the `Grammar` enum (one variant per feature this build
  has), with its ids, names, manifests, syntax relations and sites, and the
  `Grammars` set detection fills. It depends only on the language crates.
- `summarized` makes `Grammar::visit`, the dispatch of a check's work
  (`Analyze`, `Query`, `FileFacts`) to each grammar's frontend, and each
  frontend's `Summarizes`, which ties it to its `Language` in `config` and
  `rules`.

`Language::Grammar(Grammar)` is how config and rules name one. Adding a
language is its crate, one line in `each_grammar!`, and its feature. Swift,
C# and Python keep their own variants for now; moving them into the list is
a later change.

### Size

Each grammar links its parse tables into `anvil`. A grammar's compiled tables
are about 1 to 5 MB, so every language at once would make `anvil` several
times its size (31 MB today). Each language is a cargo feature of `anvil`,
`lang-<name>`. The default set is the languages agents write most, and a
build can add or drop any. The default set is chosen from what each grammar
measures, recorded here as languages are added.

### Comment rules read a paragraph as one comment

Go's doc comments run over lines, and a line in one can start with words a
label is made of: fzf's `// start of the buffer, or 0 while ...` is the second
line of a sentence, not a `// Start of ...` label. `comment-empty-label` now
only fires on a comment line with no comment line just above or below it, in
every pack. To stay cheap it joins only the lines that already read as
labels.

## Testing

Each crate has:

- summary tests on small sources: what it declares, references, imports and
  says;
- a unit test of its `unit` function on its ecosystem's layouts;
- a fixture project under `tests/fixture`, checked end to end with the
  structure pack and its own pack (`packs/<lang>/fixture`, `expected.txt`).

## Alternatives

- **One crate with every grammar behind features.** Fewer crates, but no
  place for a language's own logic, and its ecosystem's quirks would land in
  a shared file. Rejected (leostera: "separate anvil-lang-{lang} crates").
- **Loading grammars at run time** (shared libraries or WebAssembly, as
  editors do). It keeps `anvil` small, but a check would depend on grammars
  installed outside the project, built for the right platform. Compiled-in
  grammars behind features keep a check reproducible.
- **Only the grammar's `tags.scm`.** It doesn't say what imports name or
  which nodes are comments, and not every grammar has one.

## Unresolved questions

- Which languages are in the default build: decided by size and use, as
  they're measured.
- Formats without a program's structure (JSON, YAML, TOML, Markdown, SQL):
  whether a pack of comment and syntax rules is worth a language each.
