# semguard

Fast semantic rules for every agent turn.

Your agent edits; semguard runs right alongside your existing linters,
checking the whole project in milliseconds and handing back what broke
before the next turn. Keep clippy, ESLint, Biome, SwiftLint, and Ruff for
compiler lints, control flow, and auto-fixes — add semguard for custom
semantic rules at any scope, from single-file anti-slop checks to
whole-program module layers, import cycles, and transitive call paths
across languages.

It ships 993 rules across 50 languages — Rust, TypeScript and JavaScript,
Swift, C#, C, C++, Objective-C, Python, Go, Java, Kotlin, Dart, PHP, Ruby,
Crystal, Perl, Bash, Zsh, Makefile, OCaml, F#, Erlang, Elixir, Haskell,
Clojure, Lean, Zig, D, Carbon, Mojo, Pony, Fortran, Assembly, WebAssembly,
GDScript, Verse, Lua, Protobuf, Gleam, Julia, Nix, Odin, Datalog, Prolog,
ReScript, SQL, Spock, TOML, YAML, and JSON — and your project's own take
a few lines.

```console
$ semguard check
src/server.rs:5  error[env-chokepoint]: Only `config` reads environment variables.
  From: app::server::start, To: std::env::var
src/domain.rs:7  error[layers]: Nothing refers to a layer above its own.
  From: app::domain::Order::render, To: app::http::html, A: 2, B: 3
2 violations (2 errors, 0 warnings) from 2 rules, in 1ms.
```

## Get started

Paste this into your coding agent from the project root:

> Follow https://semguard.leostera.dev/install.md to set up semguard here.
> Read `AGENTS.md` and `.agents/*.md`. For conventions you can check in code,
> reuse an existing rule or write one in `.semguard/rules/`. Show me a case
> it catches and one it allows.

For example, if `.agents/config.md` says only `config` may read the
process environment, a rule should flag a read in a request handler but
allow the same read inside `config`. Cite the guide in the rule comment
so the next person knows why the check exists. Leave workflow guidance
in prose.

### Manual setup

Install the CLI with Cargo, npm, or the release script:

```sh
cargo install semguard
```

```sh
npm install -g semguard   # or: npx semguard check
```

```sh
curl -fsSL https://semguard.leostera.dev/install.sh | sh
```

Then, in your project:

```sh
semguard init     # turns on the rule packs for the project's languages
semguard check    # checks the whole project
```

`semguard init` writes a `semguard.toml` with the packs for the languages it
finds. A project that already has violations adopts semguard without fixing
them first: `semguard baseline` accepts what a check finds now, and only new
violations fail after that.

In a Git working tree, interactive init also offers **pre-commit**, **pre-push**,
**both**, or **none** (the default). To choose without a prompt, run
`semguard init --git-hooks pre-push`, even if `semguard.toml` already exists.
CI and piped commands install nothing unless you pass the flag. The hooks run
`semguard check` on the working tree, including unstaged changes. Pre-push
checks only when pushing the checked-out commit, not other refs or deletions.
Use CI to verify the exact commit. Existing hooks and `core.hooksPath` are
left alone; with a hook manager, add `semguard check` there instead.

Checks skip source files matched by `.gitignore`, including nested rules
and `!` exceptions. Running from a subdirectory of a configured project
checks that project. Use `semguard check --root .` to check just the
current directory with its own configuration or the built-in defaults.

Inside a Git or semguard project the CLI uses the background server.
Outside one, an explicit check runs in the foreground: interrupting it
stops the scan. `--no-server` runs any check in the foreground.

### In your agent

Plugins run only in projects with `semguard.toml` or `.semguard/rules/`.
You can still run `semguard check` yourself without either.
In v0.6, the plugin compares the end of a turn with its start. If the turn
introduced an error, it asks for a correction **once per user prompt**. An
unchanged finding, warnings alone, or a checker that fails or times out do
not ask for another reply. Run `semguard check` for the full report.

- **Claude Code:** `/plugin marketplace add leostera/semguard`, then
  `/plugin install semguard@semguard`.
- **Codex:** `codex plugin marketplace add leostera/semguard`, then
  `codex plugin add semguard@semguard`.
- **opencode** (2.3 or later): add `"plugins": ["opencode-semguard"]` to
  `opencode.json`.
- **pi:** `pi install npm:pi-semguard`.

Or let the agent ask semguard itself, over MCP. It can ask what the project's
rules are and why, check the project, and try a rule before writing it:

```sh
claude mcp add semguard -- semguard mcp
codex mcp add semguard -- semguard mcp
pi mcp add semguard -- semguard mcp
```

### In CI

One step after the checkout. Each new violation shows up on its line of
the pull request's diff, and violations in the project's baseline don't
fail it:

```yaml
- uses: actions/checkout@v5
- uses: leostera/semguard@v0
```

semguard reads the project as it is, so install its dependencies in a step
before, as its build does.

<!-- defects:start -->
## How fast, after every edit

The time from an edit to the report, with the whole project checked by each tool's rules for the defects planted below, its import-cycle rule too if it has one.

| project | LOC | semguard | its language's linters |
| --- | --: | --: | --- |
| ripgrep (Rust) | 58,485 | 56 ms | clippy 639 ms |
| zod (TypeScript) | 104,251 | 77 ms | ESLint 595 ms, oxlint 631 ms, Biome 1.45 s |
| Alamofire (Swift) | 43,746 | 28 ms | SwiftLint 106 ms |
| swift-nio (Swift) | 211,110 | 53 ms | SwiftLint 189 ms |
| httpx (Python) | 17,753 | 16 ms | Ruff 16 ms |
| django (Python) | 532,273 | 182 ms | Ruff 154 ms |
| uv (Rust) | 600,502 | 250 ms | clippy 4.39 s |

Medians of 7 runs on an Apple M1 Ultra, 2026-12-02.

## Built to complement your linters

| check | example | semguard | clippy | ESLint | oxlint | Biome | SwiftLint | Ruff |
| --- | --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| **What a rule can see** | |  |  |  |  |  |  |  |
| Types | what `x.save()` calls; an unawaited promise | ◐, as written; Rust's inferred, by rust-analyzer | ✓, rustc's | ✓, typescript-eslint | ✓, --type-aware | ◐, its own inference | ◐, analyze, from a build | ◐, local inference |
| Control flow | unreachable code; a path that doesn't return | —, nesting and order only | ✓, MIR | ✓, code paths | ✓ | ✓ | —, style only | ◐, RET503 |
| Imports and exports, resolved | what `import { x } from './a'` names | ✓, to files and symbols | ✓, rustc's | ✓, import-x | ✓, import plugin | ✓, module graph | ◐, analyze | ◐, a file at a time |
| Rules over many files | unused exports; a layer; a cycle | ✓, any, whole program | ◐, a crate at a time | ◐, import-x's rules | ◐, import plugin's | ◐, module graph's | ◐, analyze's | — |
| The call graph, transitively | nothing a handler calls reads the clock | ✓ | — | — | — | — | — | — |
| One rule for every language | no module cycles, in every language | ✓, all it reads | —, one | —, one | —, one | —, one | —, one | —, one |
| Only what a change introduced | no new callers of `legacy` | ◐, baseline file | — | ◐, suppressions file | — | ◐, changed files | ◐, baseline file | ◐, noqa comments |
| A rule of your own | in your repo, checked with the rest | ✓, Datalog, whole program | — | ◐, JS plugin, per file | ◐, JS plugin, per file | ◐, GritQL, per file | ◐, regex, per file | — |
| Fixes what it finds | `--fix` | — | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| **Defects planted in real projects** | |  |  |  |  |  |  |  |
| A pattern in one file | `dbg!(n)`, `console.log(n)`, `x!`, `except:` | ✓ | ✓ | ✓ | ✓ | ✓ | ◐ | ✓ |
| Commented-out code | `// buffer.resize(capacity, 0);` | ✓ | — | — | — | — | — | ✓ |
| A comment that narrates a change | `// Changed this to use the new buffer instead of the old one.` | ✓ | — | — | — | — | — | — |
| A stubbed function (Python) | `def charge(order): pass` | ✓ |  |  |  |  |  | — |
| Modules that import each other | `a` imports `b`, `b` imports `a` | ✓ | — | ✓ | ✓ | ✓ |  | — |
| A layer that depends on the one above it | `core` calls into `http` | ✓, a project rule | — | ✓, by path | ✓, by path | ✓, by path | ✓, a regex | ✓, by path |
| What a function reaches through others | a handler → `core.settings()` → `os.environ` | ✓ | — | — | — | — | — | — |

- The linters keep a layer by path: a file glob and the text of an import, or a regex. semguard's rule is about what the names resolve to.
<!-- defects:end -->

## Your own rules

A rule is a few lines of Datalog over your program's graph: its modules,
types and functions, and what refers to what. Its comment says what must
hold, and every answer is a violation:

```prolog
% .semguard/rules/env-chokepoint.dl
% Only `config` reads environment variables.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")
```

Rules work at any scope — from single-file conventions to whole-program
architecture across languages:

```prolog
% .semguard/lib/layers.dl
layer("app::http", 3).
layer("app::domain", 2).
in_layer(S, L) :- layer(M, L), within(S, M).

% .semguard/rules/layers.dl
% Nothing refers to a layer above its own.
ref(From, To, _, File, Line), in_layer(From, A), in_layer(To, B), A < B
```

`semguard rules` lists a project's rules with what each one checks, and
`semguard query` answers a draft rule before you save it.

## Rule packs

| pack | rules | what it checks |
| --- | --: | --- |
| rust | 50 | `unwrap` and panics outside tests, string errors, `_` arms, `unsafe` without `SAFETY`, unnamed tuples, free functions that want to be methods, swappable primitive arguments. |
| typescript | 31 | `any`, `as`, `!`, `@ts-ignore`, `.only` tests, `console`, empty `catch`, barrels. |
| swift | 38 | `!`, `try!`, `as!`, GCD, `@unchecked Sendable`, `ObservableObject`, `AnyView`. |
| csharp | 39 | `async void`, `.Result`, `catch {}`, `throw ex;`, `== null`, `DateTime.Now`, `new HttpClient()`. |
| python | 29 | bare and silent `except`, mutable defaults, placeholder bodies, `Any`, `print`, `requests` without `timeout`. |
| go | 21 | `panic` and `os.Exit` in libraries, `fmt.Println` left in, `if err != nil {}`, `context.TODO()`, sleeps in tests, bare `//nolint`. |
| java | 22 | empty and broad `catch`es, `throws Exception`, `printStackTrace()`, `System.out` and `System.exit` in libraries, sleeps in tests, placeholder bodies, `@SuppressWarnings("all")`. |
| structure | 4 | Any language: module cycles, wide modules, long files, large types. |
| anti-slop | 23 | Dillon Mulroy's anti-slop rules for TypeScript. |

Each language pack also checks comments the way agents write them:
comments that narrate a change or restate the code, vague TODOs, banners
and commented-out code. Turn packs and rules on and off in `semguard.toml`:

```toml
[rules]
packs = ["rust", "structure"]
deny = ["rust/no-unwrap"]
off = ["structure/long-files"]
```
