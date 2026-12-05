import assert from "node:assert/strict";
import { getEventListeners } from "node:events";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, type TestContext } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";

import { check } from "./check.ts";

const bin = fileURLToPath(new URL("../test/fixtures/checker.sh", import.meta.url));
const report = JSON.stringify({ passed: false, violations: [], rules: [], timings_ms: { total: 1 } });
const heldPipe = `sleep 5 & echo $! > helper; echo $$ > leader; echo '${report}'; exit 1`;

function fixture(t: TestContext, script: string): string {
  const root = mkdtempSync(join(tmpdir(), "pi-semguard-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  writeFileSync(join(root, "scenario"), script);
  return root;
}

function gone(pid: number): boolean {
  try { process.kill(pid, 0); } catch (err) {
    if ((err as NodeJS.ErrnoException).code === "ESRCH") return true;
    throw err;
  }
  return false;
}

async function waitFor(predicate: () => boolean, message: string) {
  for (let i = 0; i < 100; i++) {
    if (predicate()) return;
    await delay(10);
  }
  assert.fail(message);
}

function pid(root: string, name: string): number {
  return Number(readFileSync(join(root, name), "utf8").trim());
}

test("unavailable or unparseable checkers don't produce findings", async (t) => {
  const root = fixture(t, "echo not-a-report; exit 1");
  assert.equal((await check(join(root, "missing"), root)).kind, "failed");
  assert.equal((await check(bin, root)).kind, "failed");
});

test("exit 1 with a complete report is actionable before the deadline", async (t) => {
  const root = fixture(t, `echo '${report}'; exit 1`);
  assert.equal((await check(bin, root)).kind, "report");
});

for (const [name, script, processFile] of [
  ["checker ignoring TERM", "trap '' TERM; echo $$ > leader; exec sleep 5", "leader"],
  ["helper retaining an exited checker's pipes and valid report", heldPipe, "helper"],
] as const) {
  test(`timeout discards output and kills the ${name}`, { timeout: 3500 }, async (t) => {
    const root = fixture(t, script);
    assert.deepEqual(await check(bin, root), { kind: "failed", message: "semguard check stopped (budget 1000ms)" });
    const owned = pid(root, processFile);
    // The turn doesn't wait for a close callback. Allow the OS to reap after SIGKILL.
    await waitFor(() => gone(owned), `${name} survived the deadline`);
  });
}

test("an already-aborted check never starts a process", async (t) => {
  const root = fixture(t, "echo $$ > leader");
  assert.deepEqual(await check(bin, root, AbortSignal.abort()), { kind: "failed", message: "semguard check cancelled" });
  assert.equal(existsSync(join(root, "leader")), false);
});

test("abort releases a manual check and kills the helper even after the checker exited", { timeout: 4000 }, async (t) => {
  const root = fixture(t, heldPipe);
  const ctl = new AbortController();
  const checking = check(bin, root, ctl.signal, "manual"); // 120s budget must not be what rescues this test
  await waitFor(() => existsSync(join(root, "leader")) && gone(pid(root, "leader")), "checker did not exit");
  const helper = pid(root, "helper");
  assert.equal(gone(helper), false);
  ctl.abort();
  assert.deepEqual(await checking, { kind: "failed", message: "semguard check cancelled" });
  assert.equal(getEventListeners(ctl.signal, "abort").length, 0);
  await waitFor(() => gone(helper), "helper survived cancellation");
});
