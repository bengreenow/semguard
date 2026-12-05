import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, type TestContext } from "node:test";
import { setTimeout as delay } from "node:timers/promises";

import { HookError, parseAnswer, runHook, supportsReview, Turns } from "./hook.ts";

test("an answer is to go on, to tell the person, or nothing", () => {
  assert.deepEqual(parseAnswer(""), { kind: "nothing" });
  assert.deepEqual(parseAnswer('{"decision":"block","reason":"fix it"}\n'), { kind: "continue", reason: "fix it" });
  assert.deepEqual(parseAnswer('{"systemMessage":"still broken"}'), { kind: "tell", message: "still broken" });
  assert.throws(() => parseAnswer('{"decision":"block"}'), HookError);
  assert.throws(() => parseAnswer("oops"), HookError);
});

// /bin/sh hook opencode reads 'hook' from cwd. Use one known executable, not
// fresh unsigned executables whose macOS launch checks consume the test budget.
const bin = "/bin/sh";
function fixture(t: TestContext, script: string): string {
  const root = mkdtempSync(join(tmpdir(), "opencode-semguard-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  writeFileSync(join(root, "hook"), script);
  return root;
}

test("the hook gets the turn's moment, session and directory as Claude Code's hooks do", async (t) => {
  const root = fixture(t, 'cat > input.json; echo \'{"decision":"block","reason":"fixture"}\'');
  assert.equal((await runHook(bin, "Stop", "ses_1", root)).kind, "continue");
  const sent = JSON.parse(readFileSync(join(root, "input.json"), "utf8"));
  assert.deepEqual(sent, { hook_event_name: "Stop", session_id: "ses_1", cwd: root });
});

test("automatic hooks do not even spawn semguard without project opt-in", async (t) => {
  const root = fixture(t, "cat >/dev/null");
  mkdirSync(join(root, ".semguard"));
  writeFileSync(join(root, ".semguard", "baseline.json"), "{}");
  const turns = new Turns();
  const missing = join(root, "missing-semguard");
  assert.deepEqual(await turns.run(missing, "UserPromptSubmit", "s", root), { kind: "nothing" });
  assert.deepEqual(await turns.run(missing, "Stop", "s", root), { kind: "nothing" });
  const config = join(root, "semguard.toml");
  writeFileSync(config, "");
  await assert.rejects(turns.run(missing, "UserPromptSubmit", "s", root), HookError);
  assert.deepEqual(await turns.run(bin, "UserPromptSubmit", "s", root), { kind: "nothing" });
  unlinkSync(config);
  assert.deepEqual(await turns.run(missing, "Stop", "s", root), { kind: "nothing" });
  writeFileSync(config, "");
  assert.deepEqual(await turns.run(missing, "Stop", "s", root), { kind: "nothing" });
});

test("an idle correction cannot re-arm another review or consume another session", async (t) => {
  const root = fixture(t, `case $(cat) in *Stop*) echo '{"decision":"block","reason":"fixture"}';; esac`);
  writeFileSync(join(root, "semguard.toml"), "");
  const turns = new Turns();
  await Promise.all(["a", "b"].map((id) => turns.run(bin, "UserPromptSubmit", id, root)));
  for (const id of ["a", "b"]) {
    assert.equal((await turns.run(bin, "Stop", id, root)).kind, "continue");
    assert.deepEqual(await turns.run("/nonexistent", "Stop", id, root), { kind: "nothing" });
  }
});

for (const [what, script] of [
  ["a checker ignoring TERM", "trap '' TERM; echo $$ > pid; exec sleep 30"],
  ["a helper keeping the exited checker's pipes open", "sleep 30 & echo $! > pid; exit 0"],
] as const) {
  test(`${what} cannot hold open the turn or survive its budget`, { timeout: 4000 }, async (t) => {
    const root = fixture(t, script);
    await assert.rejects(runHook(bin, "Stop", "s", root), /stopped \(budget/);
    const pid = Number(readFileSync(join(root, "pid"), "utf8"));
    // SIGKILL may have just been sent; allow the OS to reap before checking ESRCH.
    for (let i = 0; i < 40; i++) {
      try { process.kill(pid, 0); } catch { break; }
      await delay(10);
    }
    assert.throws(() => process.kill(pid, 0), { code: "ESRCH" });
  });
}

test("don't register only half a review on older hosts", () => {
  for (const version of [undefined, "unknown", "2.0.20", "1.9.4"]) assert.equal(supportsReview(version), false);
  assert.equal(supportsReview("2.3.0"), true);
});

test("semguard failing or missing is an error, not an answer", async (t) => {
  const root = fixture(t, "echo broken >&2; exit 1");
  await assert.rejects(runHook(bin, "Stop", "s", root), /exited with 1: broken/);
  await assert.rejects(runHook("/nonexistent/semguard", "Stop", "s", root), HookError);
});
