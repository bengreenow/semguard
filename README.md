# anvil

Keep your program's shape: state what must stay true about its graph,
and check it on every change.

```prolog
% .anvil/rules/env-chokepoint.dl
% Only `config` reads environment variables.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")
```

```console
$ anvil check
error[env-chokepoint]: Only `config` reads environment variables.
  --> src/server.rs:31
   = From: app::server::start, To: std::env::var
```

anvil extracts the graph of a program (its symbols, what contains what,
what refers to what) and runs your rules, written in Datalog, against it.
Every answer to a rule is a violation. Cycles between modules, a second
way to read configuration, `domain` depending on `http`, a trait with a
single implementation: each is a few lines in `.anvil/rules/`.

A linter sees deep into a file: its types, its control flow, and how to
fix it. anvil sees the whole program, in five languages, so a rule can be
about all of it: which layer calls which, what a handler reaches through
what it calls, what a change added. After an edit it's faster than clippy
and ESLint, about as fast as oxlint, Biome and SwiftLint, and slower than
Ruff. These are open-source projects with one defect planted and the whole
project checked after it ([bench/defects.ts](bench/defects.ts)):

<!-- defects:start -->
### What each tool can check

| check | example | anvil | clippy | ESLint | oxlint | Biome | SwiftLint | Ruff |
| --- | --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| **What a rule can see** | from each tool's documentation |  |  |  |  |  |  |  |
| Types | what `x.save()` calls; an unawaited promise | ◐, as written; Rust's inferred, by rust-analyzer | ✓, rustc's | ✓, typescript-eslint | ✓, --type-aware | ◐, its own inference | ◐, analyze, from a build | ◐, local inference |
| Control flow | unreachable code; a path that doesn't return | —, nesting and order only | ✓, MIR | ✓, code paths | ✓ | ✓ | —, style only | ◐, RET503 |
| Imports and exports, resolved | what `import { x } from './a'` names | ✓, to files and symbols | ✓, rustc's | ✓, import-x | ✓, import plugin | ✓, module graph | ◐, analyze | ◐, a file at a time |
| Rules over many files | unused exports; a layer; a cycle | ✓, any, whole program | ◐, a crate at a time | ◐, import-x's rules | ◐, import plugin's | ◐, module graph's | ◐, analyze's | — |
| The call graph, transitively | nothing a handler calls reads the clock | ✓ | — | — | — | — | — | — |
| One rule for every language | no module cycles, in all five | ✓, five | —, one | —, one | —, one | —, one | —, one | —, one |
| Only what a change introduced | no new callers of `legacy` | ✓, --base, and its facts | — | ◐, suppressions file | — | ◐, changed files | ◐, baseline file | ◐, noqa comments |
| A rule of your own | in your repo, checked with the rest | ✓, Datalog, whole program | — | ◐, JS plugin, per file | ◐, JS plugin, per file | ◐, GritQL, per file | ◐, regex, per file | — |
| Fixes what it finds | `--fix` | — | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| **Defects planted in real projects** | measured |  |  |  |  |  |  |  |
| A pattern in one file | `dbg!(n)`, `console.log(n)`, `x!`, `except:` | ✓ | ✓ | ✓ | ✓ | ✓ | ◐ | ✓ |
| Commented-out code | `// buffer.resize(capacity, 0);` | ✓ | — | — | — | — | — | ✓ |
| A comment that narrates a change | `// Changed this to use the new buffer instead of the old one.` | ✓ | — | — | — | — | — | — |
| A stubbed function (Python) | `def charge(order): pass` | ✓ |  |  |  |  |  | — |
| Modules that import each other | `a` imports `b`, `b` imports `a` | ✓ | — | ✓ | ✓ | ✓ |  | — |
| A layer that depends on the one above it | `core` calls into `http` | ✓, a project rule | — | ✓, by path | ✓, by path | ✓, by path | ✓, a regex | ✓, by path |
| What a function reaches through others | a handler → `core.settings()` → `os.environ` | ✓ | — | — | — | — | — | — |

- The linters keep a layer by path: a file glob and the text of an import, or a regex. anvil's rule is about what the names resolve to.
- oxlint missed n8n's cycle: in a checkout without its packages installed, as a CI job before its install, it can't read n8n's tsconfigs, which extend one of them. Given one it can read, it finds it. anvil missed it too, until it resolved relative imports without the tsconfig.

### How fast each finds a defect after an edit

| project | files | anvil | other tools | first run (cold): anvil | other tools |
| --- | --: | --: | --- | --: | --- |
| ripgrep (Rust) | 105 | 74 ms | clippy 554 ms | 186 ms | clippy 4.61 s |
| zod (TypeScript) | 517 | 169 ms | ESLint 528 ms, oxlint 169 ms, Biome 220 ms | 492 ms | ESLint 3.56 s, oxlint 169 ms, Biome 215 ms |
| Alamofire (Swift) | 101 | 50 ms | SwiftLint 102 ms | 139 ms | SwiftLint 162 ms |
| swift-nio (Swift) | 558 | 153 ms | SwiftLint 189 ms | 534 ms | SwiftLint 447 ms |
| httpx (Python) | 60 | 25 ms | Ruff 15 ms | 111 ms | Ruff 21 ms |
| django (Python) | 2,943 | 1.09 s | Ruff 155 ms | 2.79 s | Ruff 847 ms |
| uv (Rust) | 772 | 382 ms | clippy 3.76 s | 999 ms | clippy 42.0 s |

Medians of 7 runs (3 cold), each one edit and then the whole project checked, on an Apple M1 Ultra (20 cores, 128 GB) at load 5.4 to 17.6, 2026-11-27, anvil at `d2c8151`. anvil 0.1.0, clippy 0.1.100, eslint v10.15.0, oxlint 1.95.0, biome 2.6.9, swiftlint 0.65.1, ruff 0.17.6. Each run's raw data: [2026-11-27T17-15-46-643Z-defects-mac-studio-ripgrep.json](bench/results/2026-11-27T17-15-46-643Z-defects-mac-studio-ripgrep.json), [2026-11-27T17-17-29-487Z-defects-mac-studio-zod.json](bench/results/2026-11-27T17-17-29-487Z-defects-mac-studio-zod.json), [2026-11-27T17-22-44-036Z-defects-mac-studio-Alamofire.json](bench/results/2026-11-27T17-22-44-036Z-defects-mac-studio-Alamofire.json), [2026-11-27T17-23-08-953Z-defects-mac-studio-swift-nio.json](bench/results/2026-11-27T17-23-08-953Z-defects-mac-studio-swift-nio.json), [2026-11-27T17-24-04-950Z-defects-mac-studio-httpx.json](bench/results/2026-11-27T17-24-04-950Z-defects-mac-studio-httpx.json), [2026-11-27T17-24-16-897Z-defects-mac-studio-django.json](bench/results/2026-11-27T17-24-16-897Z-defects-mac-studio-django.json), [2026-11-27T17-28-48-186Z-defects-mac-studio-uv.json](bench/results/2026-11-27T17-28-48-186Z-defects-mac-studio-uv.json).
<!-- defects:end -->

A rule file is a Datalog program: facts and rules of its own, then the
query. Rules can be recursive and count, and `.anvil/lib/*.dl` holds the
ones every rule shares:

```prolog
% .anvil/lib/layers.dl
layer("app::http", 3).
layer("app::domain", 2).
in_layer(S, L) :- layer(M, L), within(S, M).

% .anvil/rules/layers.dl
% Nothing refers to a layer above its own.
ref(From, To, _, File, Line), in_layer(From, A), in_layer(To, B), A < B
```

anvil ships rule packs too: what the most-used agent skill files and
de-slop tools ask of Rust, TypeScript, Swift, C# and Python, as 211 rules
a project turns on in `anvil.toml`. No `unwrap` outside tests, no `catch
{}`, no `async void`, no force unwraps, no silent `except:`, no stubbed
functions, no comments that narrate a change or restate the code. Each rule says why, and quotes where that comes
from. `anvil init` turns on the packs for the project's languages, and
`anvil rules --packs` lists them ([packs](packs),
[RFD0010](docs/rfds/RFD0010-rule-packs.md)):

```toml
[rules]
packs = ["rust", "structure"]
deny = ["rust/no-unwrap"]
off = ["structure/long-files"]
```

A project adopts a rule without fixing everything it finds first:
`anvil baseline` accepts what a check finds now (in
`.anvil/baseline.json`), and `anvil check --base main` holds a change
only to what `main` didn't have. Rules can ask about the base too
(`!base:ref(From, To, _, _, _)`: no new callers of `legacy`).

Where a rule needs types, `rust:method_target` says what a method call
calls, from rust-analyzer (run once per change, then kept):

```prolog
% Only `store` executes SQL.
rust:method_target(From, "sqlx::query::Query::execute", File, Line),
!within(From, "app::store")
```

TypeScript and JavaScript projects get the same relations (`symbol`,
`parent`, `within`, `defined_at`, `ref`, `dep`, cycles), extracted with
oxc, plus `ts:import`, `ts:export`, `ts:resolved`, `ts:unresolved` and
`ts:parse_error`. A rule written for Rust's shape works on them as is:

```prolog
% .anvil/rules/apps-stay-apart.dl
% The web app doesn't import the worker's code.
ref(From, To, _, File, Line), within(From, "apps/web"), within(To, "apps/worker")
```

Swift, C# and Python get them too: Swift and C# read with tree-sitter,
Python with Ruff's parser. A Swift module (`swift:Sources/App`), a C#
project (`cs:src/App`) or a Python source root (`py:src`) holds its files,
and each file its declarations (`Sources/App/User.swift#User.greet`,
`src/app/models.py#User.save`). Names resolve through extensions, imports,
namespaces, `using`s, relative imports and `self`, and what isn't the
project's is named by what it stands for (`print`, `Console.WriteLine`,
`numpy.array` for `np.array`). Each language's syntax (`swift:syntax`,
`cs:syntax`, `py:syntax`, `*:call`, `*:lines`, `*:nesting`, `*:comment`
and more) is a file's own ([RFD0009](docs/rfds/RFD0009-swift-and-csharp.md),
[RFD0014](docs/rfds/RFD0014-language-crates-and-python.md)). After a
one-file edit, a check takes 0.11 s on swift-nio, 0.27 s on jellyfin
(2,292 files) and 0.84 s on Django (2,941 files):

```prolog
% No force unwraps, `try!` or `as!`.
swift:syntax(_, Kind, File, Line), Kind != implicitly_unwrapped_optional, Kind != empty_catch

% No `async void`: its exceptions crash the process.
cs:syntax(_, async_void, File, Line)

% No mutable defaults: one list, shared by every call.
py:syntax(_, mutable_default, File, Line)
```

Rules about how code is written read a file's syntax: `ts:expr`,
`ts:binding`, `ts:function`, `ts:type`, `ts:statement`, `ts:identifier`
and more. Such a rule is checked one file at a time, as files are
extracted, and what it finds is kept with the file, so an unchanged file
isn't checked again ([RFD0005](docs/rfds/RFD0005-syntax-per-file.md)).
The [anti-slop pack](packs/anti-slop) ports anti-slop's 23 oxlint
rules this way and finds exactly what they find. On a project of 30,000
files it takes 15 s, where oxlint takes 29 s, and 3 s from the database:

```prolog
% No "shape" in symbol names.
ts:identifier(Name, Role, File, Line), Role != member, matchesRegex(Name, "(?i)shape")
```

`anvil facts --file src/main.ts` prints one file's facts, its syntax too.

Comments are facts too, in every language: their text, their words,
and the words of the code a lone comment leads, so the rules projects
give agents ("don't narrate changes", "don't restate the code", "no
vague TODOs") can be checked ([RFD0006](docs/rfds/RFD0006-agent-rules.md)).
In every language they're a file's syntax, so a rule that reads them is
checked one file at a time and only files that changed are checked again
([RFD0008](docs/rfds/RFD0008-rust-syntax-per-file.md)).
Rust's `rust:syntax` has the patterns such rules name: `_` arms, imports
in functions, `..Default::default()`, nested `if let`:

```prolog
% A comment says what the code doesn't: `// Get the user` above `getUser()`.
filler("the"). filler("a"). filler("to").
said(C, W) :- ts:comment_word(C, W), !filler(W).
unsaid(C) :- said(C, W), ts:comment_code_word(C, _), !ts:comment_code_word(C, W).
ts:comment(C, _, _, File, Line), ts:comment_code_word(C, _), said(C, _), !unsaid(C)
```

A project's languages are detected (`Cargo.toml`; `package.json` or
`tsconfig.json`; `Package.swift` or an Xcode project; a `.sln`, `.slnx`
or `.csproj`; a `pyproject.toml`, `setup.py`, `setup.cfg` or
`requirements.txt`), or named in `anvil.toml` (`[project] languages =
["typescript", "swift", "csharp", "python"]`). A TypeScript project's facts are kept in a SQLite
database per project, one file's facts at a time, and rules read it
through indexes, so an edit costs that file's extraction, not the
project's: on `fe/stratus` (30k files, 6M facts), a first check takes
17 s, and one after an edit 0.5 to 0.9 s.

It is fast enough to run after every agent turn, and the agent plugins
do: when a turn starts they record the project's violations, and when it
is about to end they hand the agent the violations the turn introduced,
with why each rule exists, at most three times a turn. They all run
`anvil hook <agent>`:

- Claude Code: `/plugin marketplace add leostera/anvil`, then
  `/plugin install anvil@anvil` ([packages/claude-anvil](packages/claude-anvil)).
- Codex: `codex plugin marketplace add leostera/anvil`, then
  `codex plugin add anvil@anvil` ([packages/codex-anvil](packages/codex-anvil)).
- opencode (2.3 or later): `"plugins": ["opencode-anvil"]` in
  `opencode.json` ([packages/opencode-anvil](packages/opencode-anvil)).
- pi: `pi install ./packages/pi-anvil` ([packages/pi-anvil](packages/pi-anvil)).

`anvil mcp` is anvil as an MCP server in code mode: its one tool,
`execute`, runs the agent's JavaScript against `anvil.check()`,
`anvil.rules()`, `anvil.relations()`, `anvil.query(source)` and the rest,
and only what the script says reaches the model. So an agent asks what
the project's rules are and why, which relations a rule reads, how a rule
is written and what a draft rule finds, and keeps of a check only the
violations of the file it edited
([RFD0011](docs/rfds/RFD0011-anvil-mcp.md),
[RFD0012](docs/rfds/RFD0012-mcp-code-mode.md)):

```js
const report = anvil.check();
return report.violations.filter((v) => v.file === "src/lib.rs");
```

The Claude Code plugin brings it; elsewhere, add it:

```sh
claude mcp add anvil -- anvil mcp
codex mcp add anvil -- anvil mcp
pi mcp add anvil -- anvil mcp
```

In GitHub Actions, one step after the checkout installs a release and
checks the project. On a pull request it checks against the base, so only
what the change adds fails, and each new violation is an annotation on its
line of the diff, with a table of them in the job's summary
([RFD0013](docs/rfds/RFD0013-setup-anvil.md)):

```yaml
- uses: actions/checkout@v5
- uses: leostera/anvil@v0
```

`check: false` only installs it, `base:` names another revision (`none`
checks everything), and `args:` adds arguments to `anvil check`.

Elsewhere, `scripts/install.sh [VERSION] [DIR]` installs a release.

`anvil check` asks `anvil server`, starting it if none runs: one daemon
per anvil home that keeps each project's last report and everything it
was computed from. A check of a project that hasn't changed is answered
by looking at its files again, and the server checks a project again as
soon as a change to it settles, so the check after an agent's edits
usually finds its answer ready. `--no-server`, `ANVIL_SERVER=off` and
`CI` check in the process instead; `anvil server status` says what the
server keeps.

See [RFD0001](docs/rfds/RFD0001-anvil.md) for the design,
[RFD0002](docs/rfds/RFD0002-anvil-server.md) for the server, and
[RFD0003](docs/rfds/RFD0003-more-rules.md) for programs, the newer
facts, base revisions and types, and
[RFD0004](docs/rfds/RFD0004-warm-facts.md) for TypeScript, the fact
database and the agent plugins, and
[RFD0010](docs/rfds/RFD0010-rule-packs.md) for the rule packs, and
[RFD0011](docs/rfds/RFD0011-anvil-mcp.md) and
[RFD0012](docs/rfds/RFD0012-mcp-code-mode.md) for `anvil mcp`, and
[RFD0013](docs/rfds/RFD0013-setup-anvil.md) for releases and GitHub
Actions.
