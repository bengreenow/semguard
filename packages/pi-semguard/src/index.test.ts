import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";

import register from "./index.ts";

type Handler = (event: object, context: ExtensionContext) => Promise<unknown>;

test("the installed extension compares full reports, including accepted duplicates", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "pi-baseline-turn-"));
  const reportPath = join(root, "report.json");
  const bin = join(root, "checker");
  writeFileSync(join(root, "semguard.toml"), "");
  writeFileSync(bin, `#!/bin/sh\nexec /bin/cat '${reportPath}'\n`, { mode: 0o700 });
  const previous = process.env.SEMGUARD_BIN;
  process.env.SEMGUARD_BIN = bin;
  t.after(() => {
    if (previous === undefined) delete process.env.SEMGUARD_BIN;
    else process.env.SEMGUARD_BIN = previous;
    rmSync(root, { recursive: true, force: true });
  });
  const handlers = new Map<string, Handler>();
  register({
    on: (name: string, handler: Handler) => handlers.set(name, handler),
    registerCommand: () => undefined,
  } as unknown as ExtensionAPI);
  const context = { cwd: root, hasUI: false, signal: new AbortController().signal } as unknown as ExtensionContext;
  const diagnostic = (line: number, status: "new" | "baselined") => ({
    rule: "r", severity: "error", summary: "Keep the invariant.",
    file: "src/lib.rs", line, status, bindings: {},
  });
  const report = (violations: ReturnType<typeof diagnostic>[]) => writeFileSync(reportPath, JSON.stringify({
    passed: !violations.some(v => v.status === "new"), violations, rules: [], timings_ms: { total: 1 },
  }));

  for (const misplacedLabel of [false, true]) {
    report([diagnostic(1, "baselined"), diagnostic(2, "baselined")]);
    await handlers.get("before_agent_start")!({}, context);
    report([
      diagnostic(1, misplacedLabel ? "new" : "baselined"),
      diagnostic(2, "baselined"),
      diagnostic(7, misplacedLabel ? "baselined" : "new"),
    ]);
    const result = await handlers.get("agent_before_settle")!({ outcome: "completed", entries: [] }, context) as {
      continue: boolean; entries: { content: string }[];
    } | undefined;
    assert.equal(result?.continue, true);
    assert.match(result!.entries[0]!.content, /src\/lib.rs:7/);
    assert.equal(await handlers.get("agent_before_settle")!({ outcome: "completed", entries: [] }, context), undefined);
  }

  report([diagnostic(1, "baselined")]);
  await handlers.get("before_agent_start")!({}, context);
  report([diagnostic(1, "baselined"), diagnostic(7, "baselined")]);
  assert.equal(await handlers.get("agent_before_settle")!({ outcome: "completed", entries: [] }, context), undefined);
});
