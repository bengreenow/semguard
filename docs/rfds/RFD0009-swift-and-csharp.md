# RFD0009 - Swift and C#

- Feature Name: `swift_and_csharp`
- Status: Accepted (by `leostera`, 2026-11-26, "can we add support for Swift and C#?")
- Author: `leostera`
- Start Date: `2026-11-26`
- Updated: `2026-11-26`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil reads Swift and C# with one new frontend, `anvil-sitter`. It parses
each file with tree-sitter into a summary, kept by its content, and
resolves every file's names against the others' declarations into the
same graph Rust's frontend builds. So `ref`, `dep`, `scc`, `fan_in` and
the rest mean what they mean for Rust and TypeScript. Each language's
syntax (`swift:*`, `cs:*`) is a file's own and is checked one file at a
time, as TypeScript's and Rust's comments are (RFD0005, RFD0008). With
the cache warm, a check after a one-file edit takes 0.05 s on Alamofire
(101 files), 0.11 s on swift-nio (558) and Newtonsoft.Json (951), and
0.27 s on jellyfin (2,292).

## Motivation

Rules about structure and about how code is written work the same in any
language, but anvil read only Rust and TypeScript. Agents write a lot of
Swift (iOS and macOS apps) and C# (.NET services, Unity). Those are the
codebases where an agent leaves slop that a rule could catch: force
unwraps and `try!` in Swift; `async void`, swallowed exceptions and
`.Result` in C#; narrating comments and oversized functions in both.

## Goals

- Swift and C# projects are detected and checked with no setup.
- The core relations mean the same in every language: a rule about
  layers or cycles reads the same for a Swift module or a C# project as
  for a Rust crate.
- A rule about how code is written reads one file. After an edit it
  costs that file's checking, and its answers are kept with the file.
- An agentic turn's check stays well under a second on large projects.

## Non-goals

- Type-checked resolution. Names are resolved as a reader would resolve
  them, by scope, imports and namespaces, not with types: no overloads
  by signature, no inherited members, no generic substitution. A method
  called on a value is resolved by its name, as in Rust.
- Parsing as the compilers do. The grammars are tree-sitter's
  (`tree-sitter-swift` 0.7, `tree-sitter-c-sharp` 0.23).
- Project files as facts (`Package.swift` targets, `.csproj`
  references). Units come from the directory layout instead (below).

## Guide-level explanation

A project is Swift if its root has `Package.swift`, an `.xcodeproj` or an
`.xcworkspace`. It is C# if the root has a `.sln`, `.slnx`, `.csproj` or
`Directory.Build.props`. Otherwise `anvil.toml` names the languages:

```toml
[project]
languages = ["swift", "csharp"]
```

The graph has the same shape as for the other languages:

- a unit at the top: a Swift module (`swift:Sources/App`) or a C#
  project (`cs:src/App`);
- its files (`Sources/App/main.swift`) inside it;
- each file's declarations inside the file, named after it
  (`Sources/App/User.swift#User.greet`).

A rule about structure reads the core relations:

```prolog
% Models don't know the app.
ref(From, To, _, File, Line), within(From, "swift:Sources/Models"), within(To, "swift:Sources/App")
```

A name that isn't the project's is outside it, under the path written
(`print`, `Date.now`, `Console.WriteLine`):

```prolog
% Log through ILogger.
ref(_, To, call, File, Line), symbol(To, external, _), startsWith(To, "Console.")
```

A rule about how code is written reads the language's syntax and is
checked one file at a time:

```prolog
% No `async void`: its exceptions crash the process. Return a Task.
cs:syntax(_, async_void, File, Line)
```

Such a rule may also read the file's own `symbol`, `parent`, `module_of`
and `defined_at`. A rule that joins a file's syntax with any other
project relation, or with another language's syntax, fails to load, as
it does for TypeScript and Rust.

### The syntax relations

Each language has the same ones, prefixed `swift:` or `cs:`:

| relation | row |
| --- | --- |
| `lines(S, N)` | a declaration spans `N` lines |
| `nesting(S, D)` | a non-type declaration's control flow nests `D` deep (`else if` doesn't) |
| `params(F, N)`, `param(F, Ix, Name, Type)` | a function's parameters |
| `returns(S, Type)` | a function's return type, or a property's or field's type |
| `modifier(S, M)` | `public`, `static`, `async`, `throws`, `@MainActor`, `[Obsolete]` |
| `syntax(S, Kind, File, Line)` | a pattern rules name, in `S` |
| `call(S, Callee, File, Line)` | a call, by its callee as written: `print`, `self.save`, `new User`, `.save` on an expression |
| `import(File, Path, Line)` | `import Foundation`, `using System.Text;` |
| `inherits(S, Name, Line)` | a base, protocol or extended type, as written |
| `comment(C, Kind, Text, File, Line)`, `comment_word(C, W)`, `comment_code_word(C, W)` | as `ts:comment` and `rust:comment` |
| `cs:namespace(S, Ns)` | the namespace of a C# type outside any type |

The `swift:syntax` kinds are `force_unwrap`, `force_try`, `force_cast`,
`implicitly_unwrapped_optional` and `empty_catch`. The `cs:syntax` kinds
are `async_void`, `null_forgiving`, `sync_over_async` (`.Result`,
`.Wait()`, `.GetResult()`), `empty_catch`, `catch_all`,
`pragma_warning_disable`, `nullable_disable`, `dynamic` and `goto`.

## Reference-level explanation

- `anvil-sitter` summarizes a file (`swift::summarize`,
  `csharp::summarize`) into a `FileSummary`, which holds:
  - its declarations, with their kind, parent and C# namespace, and
    their lines, nesting, modifiers, parameters and type;
  - every name written that may be a declaration's (`NameRef`: a path, a
    use, and what it is if the project doesn't declare it);
  - its imports, its calls on values (by name), its callees as written,
    its sites and its comments.
- The walk tracks locals (parameters, `let`s and bindings in bodies), so
  `user.save()` on a local is a method call, not a name. It stops 1,000
  nodes deep, since generated code can nest deeper than a thread's stack
  allows.
- `FileSummary` is cached by content through `FileCache`, under the
  extractor key `sitter`. Bump `summary::VERSION` whenever what's
  extracted changes.
- `layout` walks the tree with `.gitignore`s. It skips hidden
  directories and `Pods`, `Carthage`, `DerivedData`, `bin`, `obj`,
  `packages` and `node_modules`. It assigns each file a unit:
  - Swift: `<…>/Sources/<Name>/` or `<…>/Tests/<Name>/` is the module
    `Name`, as SwiftPM lays packages out. Any other file is in its top
    directory's module (most often an Xcode target), or the root's.
  - C#: the nearest directory with a `.csproj` is the project, named
    after it; else the root's.

  The `.gitignore` walk is now `anvil_cache::walk`, shared with
  TypeScript's.
- `ids`: a declaration is `path#Outer.Inner`, and a second of the same
  name in the same place (an overload) is `… #2`. So one file's facts
  name its symbols as the project's do. A test checks that every
  `symbol`, `parent`, `module_of` and `defined_at` row of a file's facts
  is one of the project's.
- `resolve` adds the units, files and declarations to the graph. A type's
  declarations form a *family*: in Swift, the type and its extensions in
  one module; in C#, every `partial` part of one full name. A family
  holds their members by name. A path resolves as follows:
  - Its first name is looked up among the members of the types it's
    written in.
  - In Swift, it is then looked up among the module's top-level
    declarations, then among those of the project modules the file
    imports. `Module.Name` resolves too.
  - In C#, it is then looked up in the namespace and the namespaces
    enclosing it, then in the `using`d ones. An alias stands for its
    target, a `using static` type's members are in scope, and a fully
    qualified path resolves through namespaces.
  - The rest of the path is looked up among members. When it runs into a
    value (a property, a field, a variable), a call becomes a `method`
    reference to each method of its name, and a `value` reference to the
    value. More than 8 candidates is too ambiguous to be an edge, as in
    Rust.
  - A name that isn't the project's becomes an external symbol under the
    path written, joined with `.` (`Graph::external_in`). This applies to
    types and to calls of a bare or capitalized name. A name on a value
    (`shared.save`) isn't one: it's a method call.
- `SymbolKind` gains `Other(kind)` and `Namespace(kind)`, kinds in a
  frontend's own words. `Namespace` is a module for `module_of` and for
  lifting: `module`, `project`, `file`. A declaration's kind is
  `class`, `struct`, `enum`, `protocol`, `extension`, `actor`,
  `interface`, `record`, `delegate`, `function`, `method`,
  `constructor`, `property`, `field`, `variable`, `event`, `variant` or
  `type`.
- `anvil-check` builds one graph: Rust's, then Swift's and C#'s, then the
  core facts once. `rules::Language` gains `Swift` and `CSharp`.
  `rust_files` becomes `syntax_files`, generic over a `Summarized`
  source, and keeps each language's answers in `trees/<worktree>.<lang>-checked`.
- The comment helpers (`comments::text`, `code_led`, `Lines`,
  `CommentKind`) move to `anvil-graph`, shared by Rust, Swift and C#.
  Rust's output and summaries are unchanged.
- Type facts (rust-analyzer) are keyed by what Rust read. That key now
  leaves out `Inputs::entries` listings, which only other languages'
  walks and language detection make (Rust lists with `read_dir`). So
  detecting languages from the root's listing doesn't make a new root
  file run rust-analyzer again.

## As built

Release build, M4 Pro, load average about 7. Medians of 5 runs. Cold
means a fresh anvil home; warm means nothing changed; edit means one
file changed.

| project | files | cold | warm | edit |
| --- | --- | --- | --- | --- |
| Alamofire | 101 | 0.13 s | 0.05 s | 0.05 s |
| swift-nio | 558 | 0.39 s | 0.10 s | 0.11 s |
| Newtonsoft.Json | 951 | 0.40 s | 0.12 s | 0.11 s |
| jellyfin | 2,292 | 0.68 s | 0.29 s | 0.27 s |

On jellyfin, a warm check spends 210 ms loading summaries (one open
and close per file, as Rust's did before RFD0007), 48 ms resolving, and
20 ms on everything else.

Resolution first took 277 ms on jellyfin. It allocated a string per
namespace tried, per name, and most names (`Task`, `string`) are tried
in every namespace. An index of each namespace's child namespaces, with
lookups by `&str` and families by index, took it to 48 ms.

How well it reads them, on the same projects:

- tree-sitter fails somewhere in 35 of 659 Swift files and 43 of 3,243
  C# files: `#if` inside an expression, `#error`, `nonisolated(unsafe)`,
  C# 12 collection expressions. It recovers, and the rest of the file is
  read. A missing node isn't counted as a failure: tree-sitter-swift
  parses every `()` with a zero-width one, which first counted 118 of
  swift-nio's files.
- A sample of `force_unwrap`, `force_try` and `force_cast` sites in
  swift-nio, and of `nesting` above 4 in jellyfin, were all what they
  claim.

Tests:

- `crates/anvil-sitter/tests/sitter.rs`: both summaries; names resolved
  through extensions, imports, module-qualified paths, `using`,
  `using static` and namespaces; a file's facts against the project's.
- `crates/anvil/tests/sitter.rs`: detection, `anvil.toml` languages,
  cross-module and cross-project references, aliases, file rules kept
  with their files, and `anvil facts --file`.

## Drawbacks

- Without types, an inherited member resolves to the type it's called
  on, and a call on a value is a guess by name.
- Units come from the layout, not the project files. An Xcode project
  with several targets in one directory is one module, and a C# project
  that includes files outside its directory loses them to another.
- Detection looks only at the root. A repository whose solution is in
  `src/` (Newtonsoft.Json) names its language in `anvil.toml`.

## Rationale and alternatives

- **SourceKit-LSP, Roslyn or SCIP indexers for resolution.** They give
  types, but need a toolchain and a build. That takes seconds to minutes,
  where anvil needs well under a second per turn. They could add type
  facts later, as rust-analyzer does for Rust.
- **A crate per language.** The two frontends share the summary, the
  walk's state, facts, layout, ids and the resolution's skeleton. What
  differs is each grammar's node names and each language's scoping.
- **Make every syntax relation the project's, as `rust:syntax` is.** It
  would let syntax join `ref`, but every check would pay for every
  file's syntax. Ids that need no resolution make the per-file model
  possible here, where Rust's resolution-made ids don't.

## Unresolved questions

- Should units come from `Package.swift` and `.csproj` files when
  they're there?
- Should a file that doesn't parse be a fact (`swift:parse_error`)?

## Future possibilities

- Keep the summaries of a worktree in one blob, to save jellyfin's
  210 ms of opens.
- Type facts from SourceKit-LSP or Roslyn, for `method` references.
- Rule packs for each language's agent rules, as `examples/anti-slop` is
  for TypeScript (done: RFD0010).
