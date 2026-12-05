import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { check } from "./check.ts";

test("unavailable or unparseable checkers don't produce findings", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "pi-semguard-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const bin = join(root, "checker");
  assert.equal((await check(bin, root)).kind, "failed");
  writeFileSync(bin, "#!/bin/sh\necho not-a-report; exit 1\n", { mode: 0o700 });
  assert.equal((await check(bin, root)).kind, "failed");
});

test("a checker ignoring TERM is gone when an automatic check gives up", { timeout: 4000 }, async (t) => {
  const root = mkdtempSync(join(tmpdir(), "pi-semguard-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const bin = join(root, "hang");
  writeFileSync(bin, "#!/bin/sh\ntrap '' TERM; echo $$ > pid; exec sleep 30\n", { mode: 0o700 });
  assert.equal((await check(bin, root)).kind, "failed");
  const pid = Number(readFileSync(join(root, "pid"), "utf8"));
  assert.throws(() => process.kill(pid, 0), { code: "ESRCH" });
});
