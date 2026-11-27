# RFD0012 - anvil mcp in code mode

- Feature Name: `mcp_code_mode`
- Status: Accepted (by `leostera`, 2026-11-27, "make sure the `anvil mcp` is actually using codemode style tools instead of shoving a lot of mcp-level tools")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

`anvil mcp` has one tool, `execute`. It runs a JavaScript script against an
`anvil` object, and only what the script says reaches the model. The nine
tools of RFD0011 (`check`, `rules`, `rule`, `packs`, `relations`, `language`,
`query`, `facts`, `server_status`) are now functions of `anvil`. They answer
data rather than text. The tool's description is their TypeScript
declaration (`crates/anvil/src/mcp/anvil.d.ts`).

## Motivation

Each of RFD0011's tools answered text for the model, so an agent paid for
all of an answer to use a line of it:

- A `check` of anvil itself answered 19,208 characters: 56 warnings, then
  why each rule exists. A script that keeps the violations of the file the
  agent edited says 108 characters.
- A question that joins answers, such as "the rules that read
  `rust:syntax`, and their kinds", took one call per answer, and the model
  did the join in its context.
- `limit`, `prefix` and `search` arguments existed only to cut answers
  down. Each new question would have needed another.

Code mode (Cloudflare's Code Mode, pi's `codemode`) answers this: models
write code against a typed API better than they chain tool calls, and a
script filters, counts and joins before the model reads anything.

## Goals

- One tool, whose description is enough to write a script: the API's
  declarations and an example.
- Every RFD0011 answer is still reachable, as data.
- A script can't touch the machine: no files, network, processes or timers.
- A runaway script ends, and a loud one is cut.

## Non-goals

- Async host functions or parallel calls. anvil's answers come from the same
  process, and a check from the server; neither gains from concurrency
  within one script.
- State kept between scripts.
- Other languages than JavaScript.

## Guide-level explanation

```js
// The new errors in the file just edited, with why their rules exist.
const report = anvil.check();
const why = Object.fromEntries(report.rules.map((r) => [r.name, r.help]));
return report.violations
  .filter((v) => v.status === "new" && v.file === "src/lib.rs")
  .map((v) => `${v.rule} ${v.file}:${v.line}\n  ${why[v.rule]}`)
  .join("\n");
```

```js
// Draft a rule, and see what it finds before writing it.
const kinds = anvil.relations().find((r) => r.name === "rust:syntax").kinds;
const found = anvil.query(`rust:syntax(S, glob_import, File, Line)`);
return { kinds, found: found.length, first: found.slice(0, 3) };
```

| function | answers |
| --- | --- |
| `check()` | the report `anvil check --format json` prints, from the server |
| `rules()` | the project's rules: name, severity, summary, help, path, scope, reads |
| `rule(name)` | one rule, with its source |
| `packs()` | each pack: on or not, summary, languages, sources, rules and their severities |
| `relations()` | each relation: name, args, doc, whose syntax it is, kinds |
| `language()` | the rule language guide, as Markdown |
| `query(source)` | the answers to a query or a draft rule, as objects |
| `facts(file, relations?)` | a file's facts, as `{ relation, args }` |
| `server()` | what the server runs and keeps, or null |

`text(value)`, `console.log(...)` and a `return`ed value are the output.
The tool's `root` argument asks about another project than the one
`anvil mcp` started in.

## Reference-level explanation

### Architecture and boundaries

- `crates/anvil/src/mcp.rs`: the protocol, now the official Rust SDK's
  (`rmcp` 3.12, stdio transport) rather than RFD0011's hand-written
  JSON-RPC. `Anvil` is an `rmcp::ServerHandler`: `initialize` and the
  protocol revision are `rmcp`'s, `tools/list` has `execute`, whose
  description is a paragraph, an example and `anvil.d.ts`, and `tools/call`
  of any other tool is a protocol error (-32602): "anvil has no tool `x`;
  it has `execute`". Requests are answered concurrently, each script on a
  blocking thread of its own, so responses come as they finish.
- `crates/anvil/src/mcp/script.rs`: the sandbox, QuickJS through
  `rquickjs` 0.14. Each call gets a new runtime with a 256 MiB memory limit
  and an interrupt handler that ends the script 300 s after it started. The
  script is the body of an async function, so `return` and `await` work.
  Its globals are `text`, `console`, and `anvil`, a frozen object whose
  functions call one host function, `__host(name, json)`.
- `crates/anvil/src/mcp/api.rs`: the functions. `FUNCTIONS` names each one
  and its parameters; the prelude is built from it. Each answers a
  `serde_json::Value`, which the script receives parsed.

### Lifecycle and failure semantics

- A function that fails throws an `Error` with anvil's message, which the
  script can catch.
- A script that throws, or doesn't parse, answers `isError` with what it
  said before, then `Error: <message>` and its stack.
- A script that says nothing is told so, rather than answering empty.
- Output past 40,000 characters is cut, and says how much was cut and to
  filter in the script.
- The deadline only interrupts JavaScript. A check in progress finishes,
  and the script ends at its next instruction.

### Invariants

- `anvil.d.ts` declares exactly `FUNCTIONS`, in order, with each one's
  parameters (`api::tests`).
- A script sees no `require`, `process`, `fetch` or `setTimeout`, and
  can't replace `anvil`'s functions (`script::tests`).
- `tests/mcp.rs` covers the handshake and the one tool, each function
  through a script, a failing and a silent script, refused arguments, and a
  check answered by the server and filtered.

### Validation

The official TypeScript SDK client (`@modelcontextprotocol/sdk` 1.x)
connected, listed `execute`, and ran a script over anvil's own repository
that checked it through the server it started, counted violations by rule
and counted the Rust syntax relations. It answered in 176 ms.

| | RFD0011 | code mode |
| --- | --- | --- |
| tools listed | 9 | 1 |
| `tools/list` size | 4,333 chars | 5,782 chars |
| a check of anvil, as the model reads it | 19,208 chars | 108 chars (one file's) |

## Drawbacks

- `rquickjs` compiles QuickJS's C into anvil: a C compiler is now needed to
  build it, which `rusqlite`'s bundled SQLite already asked for.
  The release binary grew by 1.1 MB, from 25.2 MB to 26.3 MB.
- A model must write a script for a question a tool call would have
  answered directly.
- The declarations are TypeScript, which describes the JSON but isn't
  checked against it, other than by the tests above.

## Rationale and alternatives

- **Keep the nine tools and add `execute`.** The list would grow back, and
  an agent would reach for the direct tool and read all of its answer.
- **`search` and `execute`, as Cloudflare's API server has.** That server
  has thousands of endpoints to search; anvil has nine functions, whose
  declarations fit in the description.
- **Datalog as the script.** `query` already runs Datalog, but a check's
  report, the packs and the guide aren't facts, and filtering a report
  isn't a rule.
- **leostera/agents' `codemode` crate** (0.3.0), which runs
  `async () => {..}` closures on deno_core with native functions. A probe
  with one native function and a million-step loop:

  | | `codemode` (V8) | `rquickjs` (QuickJS) |
  | --- | --- | --- |
  | probe binary | 62.3 MB | 1.6 MB |
  | a run, warm | 9-10 ms | 17 ms |

  V8 is faster at the loop, but no anvil script loops much, and it would
  triple anvil's binary, which `setup-anvil` downloads on every CI run.
  It also gives every script `fetch` and `env` (and `Deno.core.ops`),
  has no deadline, doesn't capture `console`, and depends on
  `deno_core = "0"`, which resolved to a release whose `temporal_rs`
  didn't build against the newest `icu_calendar` until the icu crates were
  pinned. `script.rs` is the one module that knows the engine, so
  `codemode` can replace it once fetch and env are opt-in and it has a
  deadline.
- **Boa, a JavaScript engine in Rust.** It needs no C compiler. It wasn't
  measured: QuickJS is what pi's codemode runs, and starts a runtime per
  script cheaply enough for a tool call.

## Prior art

- Cloudflare, "Code Mode: the better way to use MCP": an MCP server's
  tools as a TypeScript API that a model writes code against.
- pi's `codemode` tool: a QuickJS sandbox whose scripts call pi's tools,
  with `text`, `console` and `return` as output.

## Unresolved questions

- Should `check` take files, so a script asks only about what the agent
  changed rather than filtering after?

## Future possibilities

- `anvil.explain(violation)`: why one violation was found, as a derivation.
- The daemon keeps each project's analysis, so `query` and `facts` are
  answered from memory.
