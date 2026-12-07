import type { PlaygroundExample } from '../public/playground-examples.js';

export const rubricExamples: (PlaygroundExample & { lang: string })[] = [
  {
    "id": "local-mcp-via-daemon",
    "lang": "rust",
    "title": "Architecture boundaries",
    "blurb": "Route mail tools through the daemon, not straight to the store.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"clankmail\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "pub mod store { pub fn unread() -> u32 { 3 } }\npub mod daemon { pub fn unread() -> u32 { crate::store::unread() } }\npub mod mcp { pub fn inbox() -> u32 { crate::store::unread() } }\n",
      ".semguard/rules/local-mcp-via-daemon.dl": "% Local MCP accesses mail through the session-scoped daemon client, not its store.\n%\n% Importing or calling the store directly would bypass the caller's mail scope.\nref(From, To, _, File, Line), within(From, \"clankmail::mcp\"), within(To, \"clankmail::store\")\n"
    }
  },
  {
    "id": "no-fixtures-in-products",
    "lang": "typescript",
    "title": "Test isolation",
    "blurb": "Keep test fixtures out of shipped modules, including re-exports.",
    "entry": "packages/mail/src/index.ts",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"typescript\"]\n",
      "package.json": "{\"type\":\"module\"}\n",
      "packages/mail/src/index.ts": "export { account } from \"../test/accounts\";\n",
      "packages/mail/test/accounts.ts": "export const account = \"test-only\";\n",
      "packages/mail/src/accounts.ts": "export const account = \"default\";\n",
      ".semguard/rules/no-fixtures-in-products.dl": "% Keep test fixtures and their synthetic credentials out of shipped TypeScript modules.\n%\n% Resolved imports include re-exports. Tests can import products, not the reverse.\nts:import_kind(File, _, Target, _), matchesRegex(File, \"^(workers|sites|packages)/[^/]+/src/\"),\nmatchesRegex(Target, \"^(tools/|specs/|(workers|sites|packages)/[^/]+/test/)\")\n"
    }
  },
  {
    "id": "project-reads",
    "lang": "rust",
    "title": "Cache correctness",
    "blurb": "Flag a project-file read that bypasses the inputs tracked by the cache.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"semguard-check\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "pub trait Inputs { fn read(&self, path: &str) -> std::io::Result<String>; }\n\npub fn load(inputs: &impl Inputs, path: &str) -> std::io::Result<String> {\n    std::fs::read_to_string(path)\n}\n",
      ".semguard/lib/code.dl": "% What semguard's rules share.\n\n% Test code: what only `cfg(test)` builds have, and the integration tests'\n% crates.\ntest_code(S) :- rust:test_only(S).\ntest_code(S) :- rust:crate(C, _, test), within(S, C).\n\n% A call in `F` of `G`, by path or by method, and where it is.\ncall_at(F, G, File, Line) :- ref(F, G, call, File, Line).\ncall_at(F, G, File, Line) :- ref(F, G, method, File, Line).\ncalls(F, G) :- call_at(F, G, _, _).\n",
      ".semguard/rules/project-reads.dl": "% The project is read only through `semguard_cache::Inputs`.\n%\n% `semguard server` reuses a report while everything it was computed from looks\n% the same (RFD0002). A read of the project that goes around `Inputs` is one\n% the server can't see change, so a report it reuses could be stale. Read\n% with `Inputs::read`, `read_dir` or `kind` instead of `std::fs`, here or in\n% anything called from here.\n%\n% `semguard_scip` reads rust-analyzer's index, not the project: its type facts\n% are kept by the digest of what `Inputs` read. `semguard_store` keeps the fact\n% database in semguard's home.\nreads_fs(S, File, Line) :- ref(S, To, _, File, Line), startsWith(To, \"std::fs::\"),\n  !within(S, \"semguard_cache\"), !within(S, \"semguard_scip\"), !within(S, \"semguard_store\").\nreads_fs(F, File, Line) :- call_at(F, G, File, Line), reads_fs(G, _, _),\n  !within(F, \"semguard_cache\"), !within(F, \"semguard_scip\"), !within(F, \"semguard_store\").\nreader(S) :- rust:crate(C, _, lib), startsWith(C, \"semguard_lang\"), within(S, C), !test_code(S).\nreader(S) :- within(S, \"semguard_check\"), !test_code(S).\nreads_fs(S, File, Line), reader(S)\n"
    }
  },
  {
    "id": "client-sdk-node-safe",
    "lang": "typescript",
    "title": "Runtime portability",
    "blurb": "Keep Worker-only imports out of a portable SDK, even inside a helper.",
    "entry": "packages/fatedb/src/runtime.ts",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"typescript\"]\n",
      "package.json": "{\"type\":\"module\"}\n",
      "packages/fatedb/src/index.ts": "import { region } from \"./runtime\";\nexport const defaultRegion = region;\n",
      "packages/fatedb/src/runtime.ts": "import { env } from \"cloudflare:workers\";\nexport const region = env.REGION;\n",
      ".semguard/lib/fatedb.dl": "% Shared FateDB reachability relations for project rules.\n\n% Runtime-only transitive reachability (ignores compile-time `import type` edges).\nreaches_runtime(Root, Root) :- ts:file(Root).\nreaches_runtime(Root, To) :- reaches_runtime(Root, From), ts:import_kind(From, _, To, value).\n",
      ".semguard/rules/client-sdk-node-safe.dl": "% The client SDK (`packages/fatedb/src/index.ts`) stays portable and never runtime-imports `cloudflare:workers` or `agents`.\n%\n% Callers use `createDatabase` in browsers, Node, Bun, and Workers alike; keep Worker-only and MCP dependencies in `server/` and `storage/`.\n\nforbidden_dep(Target) :- ts:import_kind(_, _, Target, value), Target = \"cloudflare:workers\".\nforbidden_dep(Target) :- ts:import_kind(_, _, Target, value), startsWith(Target, \"agents\").\n\nreaches_runtime(\"packages/fatedb/src/index.ts\", File),\nts:import_kind(File, _, Target, value),\nts:import(File, _, Target, _, Line),\nforbidden_dep(Target)\n"
    }
  },
  {
    "id": "json-edges",
    "lang": "rust",
    "title": "Typed data boundaries",
    "blurb": "Decode JSON at the edge. Pass typed records to the checker.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nserde_json = \"1\"\n",
      "src/lib.rs": "pub fn accepts(data: serde_json::Value) -> bool { data.is_object() }\n",
      ".semguard/lib/code.dl": "% What semguard's rules share.\n\n% Test code: what only `cfg(test)` builds have, and the integration tests'\n% crates.\ntest_code(S) :- rust:test_only(S).\ntest_code(S) :- rust:crate(C, _, test), within(S, C).\n\n% A call in `F` of `G`, by path or by method, and where it is.\ncall_at(F, G, File, Line) :- ref(F, G, call, File, Line).\ncall_at(F, G, File, Line) :- ref(F, G, method, File, Line).\ncalls(F, G) :- call_at(F, G, _, _).\n",
      ".semguard/rules/json-edges.dl": "% Untyped JSON stays at the edges.\n%\n% `serde_json::Value` frames the socket (`semguard_server::jsonrpc` and the\n% server's dispatch) and MCP's messages (`semguard mcp`, which parses each tool's\n% arguments into a type of its own), and shapes the CLI's output; everything\n% else has types.\nedge(\"semguard_server::jsonrpc\").\nedge(\"semguard_server::server\").\nedge(\"bin:semguard::mcp\").\nedge(\"bin:semguard::render\").\nat_edge(S) :- edge(M), within(S, M).\nref(From, To, _, File, Line), startsWith(To, \"serde_json::Value\"),\n!at_edge(From), !test_code(From)\n"
    }
  },
  {
    "id": "clock",
    "lang": "rust",
    "title": "Time and determinism",
    "blurb": "Measure elapsed time without reading the wall clock.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "pub fn started() -> std::time::SystemTime {\n    std::time::SystemTime::now()\n}\n",
      ".semguard/rules/clock.dl": "% Only `semguard_cache::stat` and `semguard_server::log` read the wall clock.\n%\n% Whether a file's stat can be trusted depends on how its times compare with\n% now (RFD0002), so now is read in one place; the log stamps its lines.\n% Measure durations with `Instant`.\nref(From, \"std::time::SystemTime::now\", _, File, Line),\n!within(From, \"semguard_cache::stat\"), !within(From, \"semguard_server::log\")\n"
    }
  },
  {
    "id": "printing",
    "lang": "rust",
    "title": "Output ownership",
    "blurb": "Return findings from the library; let the CLI decide what to print.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "pub fn report(count: usize) { println!(\"{count} findings\"); }\n",
      ".semguard/lib/code.dl": "% What semguard's rules share.\n\n% Test code: what only `cfg(test)` builds have, and the integration tests'\n% crates.\ntest_code(S) :- rust:test_only(S).\ntest_code(S) :- rust:crate(C, _, test), within(S, C).\n\n% A call in `F` of `G`, by path or by method, and where it is.\ncall_at(F, G, File, Line) :- ref(F, G, call, File, Line).\ncall_at(F, G, File, Line) :- ref(F, G, method, File, Line).\ncalls(F, G) :- call_at(F, G, _, _).\n",
      ".semguard/rules/printing.dl": "% Only the CLI prints.\n%\n% A library returns what it found and the binary renders it; the server's\n% stdout goes nowhere. `semguard_server::log` writes the server's log. An example\n% is a program of its own. Writing to `std::io::stdout()` or `stderr()` is\n% printing too.\nprints(\"std::print\").\nprints(\"std::println\").\nprints(\"std::eprint\").\nprints(\"std::eprintln\").\nprints(\"std::io::stdout\").\nprints(\"std::io::stderr\").\nprogram(S) :- rust:crate(C, _, bin), within(S, C).\nprogram(S) :- rust:crate(C, _, example), within(S, C).\nref(From, To, _, File, Line), prints(To), !program(From),\n!within(From, \"semguard_server::log\"), !test_code(From)\n"
    }
  },
  {
    "id": "newtype-primitives",
    "lang": "rust",
    "title": "APIs that resist misuse",
    "blurb": "Make the start and end of a time window hard to swap.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "pub fn duration(start: u64, end: u64) -> u64 { end.saturating_sub(start) }\n"
    }
  },
  {
    "id": "functions-become-methods",
    "lang": "rust",
    "title": "Behavior belongs with its type",
    "blurb": "Three free functions mutate the same Cart. Should they be methods?",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "pub struct Cart { items: usize }\n\npub fn add(cart: &mut Cart) { cart.items += 1; }\npub fn remove(cart: &mut Cart) { cart.items = cart.items.saturating_sub(1); }\npub fn clear(cart: &mut Cart) { cart.items = 0; }\n"
    }
  },
  {
    "id": "no-forwarding",
    "lang": "rust",
    "title": "Abstractions that earn their name",
    "blurb": "Review wrappers that only pass their arguments to another function.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "fn subtotal(items: &[u32]) -> u32 { items.iter().sum() }\nfn total(items: &[u32]) -> u32 { subtotal(items) }\n\npub fn receipt(items: &[u32]) -> String { format!(\"Total: {}\", total(items)) }\n"
    }
  },
  {
    "id": "comment-change-narration",
    "lang": "rust",
    "title": "Comments for the next reader",
    "blurb": "Explain the constraint worth preserving, not what changed in this PR.",
    "entry": "src/lib.rs",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      "Cargo.toml": "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "// This used to round down.\npub fn pages(bytes: usize) -> usize { bytes.div_ceil(4096) }\n"
    }
  },
  {
    "id": "skip-without-reason",
    "lang": "python",
    "title": "Exceptions with a reason",
    "blurb": "When a test is skipped, say why it cannot run.",
    "entry": "tests/test_receipt.py",
    "files": {
      "semguard.toml": "[rules]\npacks = [\"python\"]\n",
      "tests/test_receipt.py": "import pytest\n\n@pytest.mark.skip\ndef test_receipt():\n    assert render_receipt(42).endswith(\"42\")\n\n\ndef render_receipt(order_id):\n    return f\"Receipt {order_id}\"\n"
    }
  }
];
