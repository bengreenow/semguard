import assert from "node:assert/strict";
import { chmodSync, mkdtempSync, mkdirSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { HookError, parseAnswer, runHook, Turns } from "./hook.ts";

test("an answer is to go on, to tell the person, or nothing", () => {
  assert.deepEqual(parseAnswer(""), { kind: "nothing" });
  assert.deepEqual(parseAnswer('{"decision":"block","reason":"fix it"}\n'), { kind: "continue", reason: "fix it" });
  assert.deepEqual(parseAnswer('{"systemMessage":"still broken"}'), { kind: "tell", message: "still broken" });
  assert.throws(() => parseAnswer('{"decision":"block"}'), HookError);
  assert.throws(() => parseAnswer("oops"), HookError);
});

/** A stand-in for `semguard` that echoes the hook's input back as the reason. */
function fakeSemguard(script: string): string {
  const dir = mkdtempSync(join(tmpdir(), "opencode-semguard-"));
  const bin = join(dir, "semguard");
  writeFileSync(bin, `#!/bin/sh\n${script}\n`);
  chmodSync(bin, 0o755);
  return bin;
}

test("the hook gets the turn's moment, session and directory as Claude Code's hooks do", async () => {
  const bin = fakeSemguard(`input=$(cat); printf '{"decision":"block","reason":%s}' "$(printf '%s' "$input" | sed 's/"/\\\\"/g; s/^/"/; s/$/"/')"`);
  const answer = await runHook(bin, "Stop", "ses_1", tmpdir());
  assert.equal(answer.kind, "continue");
  const sent = JSON.parse(answer.kind === "continue" ? answer.reason : "{}");
  assert.deepEqual(sent, { hook_event_name: "Stop", session_id: "ses_1", cwd: tmpdir() });
});

test("automatic hooks do not even spawn semguard without project opt-in", async () => {
  const root = mkdtempSync(join(tmpdir(), "opencode-semguard-"));
  mkdirSync(join(root, ".semguard"));
  writeFileSync(join(root, ".semguard", "baseline.json"), "{}");
  const turns = new Turns();
  const missing = join(root, "missing-semguard");
  assert.deepEqual(await turns.run(missing, "UserPromptSubmit", "s", root), { kind: "nothing" });
  assert.deepEqual(await turns.run(missing, "Stop", "s", root), { kind: "nothing" });

  const config = join(root, "semguard.toml");
  writeFileSync(config, "");
  await assert.rejects(turns.run(missing, "UserPromptSubmit", "s", root), HookError);
  const quiet = fakeSemguard("cat >/dev/null");
  assert.deepEqual(await turns.run(quiet, "UserPromptSubmit", "s", root), { kind: "nothing" });
  unlinkSync(config);
  assert.deepEqual(await turns.run(missing, "Stop", "s", root), { kind: "nothing" });
  writeFileSync(config, "");
  assert.deepEqual(await turns.run(missing, "Stop", "s", root), { kind: "nothing" });
});

test("semguard failing or missing is an error, not an answer", async () => {
  await assert.rejects(runHook(fakeSemguard("echo broken >&2; exit 1"), "Stop", "s", tmpdir()), /exited with 1: broken/);
  await assert.rejects(runHook("/nonexistent/semguard", "Stop", "s", tmpdir()), HookError);
});
