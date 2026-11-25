import assert from "node:assert/strict";
import { chmodSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { HookError, parseAnswer, runHook } from "./hook.ts";

test("an answer is to go on, to tell the person, or nothing", () => {
  assert.deepEqual(parseAnswer(""), { kind: "nothing" });
  assert.deepEqual(parseAnswer('{"decision":"block","reason":"fix it"}\n'), { kind: "continue", reason: "fix it" });
  assert.deepEqual(parseAnswer('{"systemMessage":"still broken"}'), { kind: "tell", message: "still broken" });
  assert.throws(() => parseAnswer('{"decision":"block"}'), HookError);
  assert.throws(() => parseAnswer("oops"), HookError);
});

/** A stand-in for `anvil` that echoes the hook's input back as the reason. */
function fakeAnvil(script: string): string {
  const dir = mkdtempSync(join(tmpdir(), "opencode-anvil-"));
  const bin = join(dir, "anvil");
  writeFileSync(bin, `#!/bin/sh\n${script}\n`);
  chmodSync(bin, 0o755);
  return bin;
}

test("the hook gets the turn's moment, session and directory as Claude Code's hooks do", async () => {
  const bin = fakeAnvil(`input=$(cat); printf '{"decision":"block","reason":%s}' "$(printf '%s' "$input" | sed 's/"/\\\\"/g; s/^/"/; s/$/"/')"`);
  const answer = await runHook(bin, "Stop", "ses_1", tmpdir());
  assert.equal(answer.kind, "continue");
  const sent = JSON.parse(answer.kind === "continue" ? answer.reason : "{}");
  assert.deepEqual(sent, { hook_event_name: "Stop", session_id: "ses_1", cwd: tmpdir() });
});

test("anvil failing or missing is an error, not an answer", async () => {
  await assert.rejects(runHook(fakeAnvil("echo broken >&2; exit 1"), "Stop", "s", tmpdir()), /exited with 1: broken/);
  await assert.rejects(runHook("/nonexistent/anvil", "Stop", "s", tmpdir()), HookError);
});
