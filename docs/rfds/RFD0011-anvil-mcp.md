# RFD0011 - anvil mcp

- Feature Name: `anvil_mcp`
- Status: Accepted (by `leostera`, 2026-11-27, "lets make an `anvil mcp` so that an agent can connect to the running anvil daemon and ask about the rules, the grammar, etc etc")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Superseded in part by: [RFD0012](RFD0012-mcp-code-mode.md), which makes the tools functions of one `execute` tool
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

`anvil mcp` is a Model Context Protocol server on stdin and stdout. An agent
starts it in its project and asks, with tools:

- what the project's rules are and why;
- which packs there are;
- which relations a rule can read, with their arguments and what each says;
- how a rule is written;
- what a file's facts are and what a draft rule finds;
- what a check finds.

A check is answered by `anvil server`, the daemon `anvil check` asks, which
it starts if none runs. Everything else is answered from this binary, which
is the server's build. Each relation is now documented where its frontend
declares it, so the relations tool can't drift from what anvil produces.

## Motivation

The agent plugins hand an agent the violations its turn introduced,
when the turn ends (RFD0004). An agent can't ask anything first: which
rules apply, why `rust/no-unwrap` is a warning, how to write a rule the
person asked for, or what `swift:syntax` holds. It reads RFDs, or guesses,
and guessed rules fail to parse or find nothing. An MCP server is how
agents ask a tool questions, in Claude Code, Codex, opencode and pi alike.

## Goals

- An agent can learn the rule language and the relations without reading
  anvil's source or RFDs.
- It can write a rule and see what the rule finds before saving it.
- A check from the agent costs what one from `anvil check` does: the
  server's warm report.
- Relation docs are kept next to the code that produces the relations, and
  a test fails when a relation has no doc.

## Non-goals

- MCP over HTTP, resources, prompts, or the server notifying the agent of
  changes.
- Writing rules or `anvil.toml` for the agent. It has its own file tools.
- The daemon speaking MCP itself.

## Guide-level explanation

```sh
claude mcp add anvil -- anvil mcp     # the Claude Code plugin brings it too
codex mcp add anvil -- anvil mcp
pi mcp add anvil -- anvil mcp
```

| tool | answers |
| --- | --- |
| `check` | what `anvil check` prints, then why each violated rule exists; from the server |
| `rules` | the project's rules: severity, name, summary |
| `rule` | one rule: summary, why, severity, file or project scope, what it reads, its source |
| `packs` | the packs anvil ships, which are on, their languages and sources |
| `relations` | each relation's signature, scope, description, and a `*:syntax`'s kinds; by `prefix` or `search` |
| `language` | the rule language: a rule file, terms, clauses, aggregates, the library, scope, `base:`, severity |
| `query` | the answers to a query or a whole draft rule, at most `limit` |
| `facts` | a file's facts, extracted now, at most `limit` |
| `server_status` | what the server runs and keeps |

```text
> relations { "prefix": "swift:syntax" }
swift:syntax(S, Kind, File, Line)  [a Swift file's syntax]
  A pattern of how Swift is written that rules name, in declaration `S`.
  Kinds: force_unwrap, force_try, force_cast, implicitly_unwrapped_optional, empty_catch, unchecked_sendable, task_in_on_appear

> query { "query": "swift:call(S, C, File, Line), startsWith(C, \"print\")" }
S = Sources/Shop/Order.swift#Order.describe, C = print, File = Sources/Shop/Order.swift, Line = 38
S = Tests/ShopTests/OrderTests.swift#OrderTests.testTotal, C = print, File = Tests/ShopTests/OrderTests.swift, Line = 7
2 answers.
```

The root is the one `anvil mcp` finds from where it's started, as every
command does. Each tool takes `root` to ask about another.

## Reference-level explanation

### Architecture and boundaries

- `crates/anvil/src/mcp/mod.rs`: the protocol. It reads and writes
  JSON-RPC 2.0, one message a line. It answers `initialize` (in the
  client's protocol revision if it's one of 2025-06-18, 2025-03-26 or
  2024-11-05, else the newest), `ping`, `tools/list` and `tools/call`. It
  sends nothing for notifications, and -32601 for any other method.
- `crates/anvil/src/mcp/tools.rs`: the tools. Each one's arguments are a
  struct with `deny_unknown_fields`. An unknown tool or argument is a
  protocol error (-32602). A tool that fails (a broken rule, a missing
  file) answers with `isError` and the message, as MCP has tool errors
  reported to the model.
- `crates/anvil/src/mcp/language.md`: the `language` tool's guide,
  embedded. A test parses every example in it as a rule.
- The commands in `main.rs` now compute their text (`rules_text`,
  `packs_text`, `facts_text`, `query_answers`) and print it, so `anvil mcp`
  answers what the commands print.

### Data model and interfaces

`anvil_graph::Relation { name, args, doc }` replaces the `(name, arity)`
pairs every frontend declared. The arity is `args.len()`.
`anvil_check::catalog` chains the core relations and every frontend's.
For each it says whether the relation is a file's syntax (and of which
language), and, for `rust:`, `ts:`, `swift:` and `cs:syntax`, the kinds,
from the code that produces them: `SyntaxKind::ALL`, `swift::SITES`,
`csharp::SITES`, `anvil_ts::SYNTAX_KINDS`. `Relations::known()` reads the
same list.

### Lifecycle and failure semantics

- `anvil mcp` runs until stdin closes.
- `check` asks the server through `Launcher` as `anvil check` does. If no
  server answers, it checks in the process, and `ANVIL_SERVER=off` or `CI`
  make it check in the process always.
- The other tools read the project's `anvil.toml` and rules on every call,
  so an edit to a rule is seen by the next call.

### Invariants

- Every relation has a doc and named arguments, each once
  (`catalog::tests`).
- Every `*:syntax` relation lists its kinds.
- Every example in the guide parses as a rule against anvil's relations.
- `tests/mcp.rs` covers the handshake, the tool list, each tool, refused
  arguments, and a check answered by the server.

### Validation

The official TypeScript SDK (`@modelcontextprotocol/sdk` 1.x,
`StdioClientTransport`) connected to the server, listed its tools, and
called `packs`, `relations`, `check` and `server_status` on the C# pack's
fixture. The check was answered by a server it started.

## Drawbacks

- A long-lived `anvil mcp` of an older build replaces a newer server
  when it checks, as any older client does (RFD0002), until the agent
  restarts it.
- The relation docs are prose, so a test can only check that one exists,
  not that it's right.
- Outputs are text for a model, not structured content.

## Rationale and alternatives

- **The daemon speaks MCP over HTTP.** Agents would connect without
  spawning a process. But every client supports stdio servers, the
  daemon would need an HTTP stack and a port per home, and only `check`
  gains from the daemon's state. Static answers come from the same build
  either way.
- **A separate relations catalog file** (TOML, Markdown). It would drift
  from what each frontend produces. Docs at the declaration fail to
  compile when a relation is added without one.
- **Resources instead of tools** for the guide and relations. Clients
  differ in whether models can read resources, and all can call tools.

## Prior art

- rust-analyzer and language servers answer editors in one protocol over
  stdio. MCP servers answer agents the same way.
- `anvil hook` already answers each agent in its own hook protocol
  (RFD0004).

## Unresolved questions

- Should `check` take files, to check only what the agent changed?
- Should violations also come as `structuredContent`?

## Future possibilities

- The daemon keeps each project's analysis, so `query` and `facts` are
  answered from memory.
- An `explain` tool: why one violation was found, as a derivation.
- Prompts for writing a rule from a sentence of the project's agent rules.
