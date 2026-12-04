// Running `semguard hook opencode`: the same JSON Claude Code and Codex hooks send, and the
// answer they read, parsed into what the plugin does next.

import { spawn } from "node:child_process";

import { configuredRoot } from "./project.ts";

/** The moments of a turn `semguard hook` answers, by the names Claude Code gives them. */
export type Moment = "UserPromptSubmit" | "Stop";

/** What `semguard hook` says: send the agent back with `reason`, tell the person, or nothing. */
export type Answer =
  | { kind: "continue"; reason: string }
  | { kind: "tell"; message: string }
  | { kind: "nothing" };

export class HookError extends Error {}

/** Parses what `semguard hook` printed: nothing, or one JSON object. */
export function parseAnswer(stdout: string): Answer {
  if (stdout.trim() === "") return { kind: "nothing" };
  let json: unknown;
  try {
    json = JSON.parse(stdout);
  } catch (err) {
    throw new HookError(`semguard hook printed something that isn't JSON (${(err as Error).message})`);
  }
  if (typeof json !== "object" || json === null) throw new HookError("semguard hook's answer isn't an object");
  const answer = json as Record<string, unknown>;
  if (answer.decision === "block") {
    if (typeof answer.reason !== "string") throw new HookError("semguard hook blocked without a reason");
    return { kind: "continue", reason: answer.reason };
  }
  if (typeof answer.systemMessage === "string") return { kind: "tell", message: answer.systemMessage };
  return { kind: "nothing" };
}

/** Only opted-in turns get a hook process, and only in the project where they started. */
export class Turns {
  private readonly roots = new Map<string, string>();

  async run(bin: string, moment: Moment, sessionID: string, cwd: string): Promise<Answer> {
    const root = configuredRoot(cwd);
    const started = this.roots.get(sessionID);
    this.roots.delete(sessionID);
    if (root === undefined || (moment === "Stop" && started !== root)) {
      return { kind: "nothing" };
    }

    const answer = await runHook(bin, moment, sessionID, cwd);
    if ((moment === "UserPromptSubmit" && answer.kind === "nothing") || answer.kind === "continue") {
      this.roots.set(sessionID, root);
    }
    return answer;
  }
}

/** Runs `bin hook opencode` for `moment` of the session's turn, in `cwd`. */
export function runHook(bin: string, moment: Moment, sessionID: string, cwd: string): Promise<Answer> {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, ["hook", "opencode"], { cwd, stdio: ["pipe", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk: Buffer) => (stdout += chunk.toString()));
    child.stderr.on("data", (chunk: Buffer) => (stderr += chunk.toString()));
    child.on("error", (err) => reject(new HookError(`running ${bin}: ${err.message}`)));
    child.on("close", (code) => {
      if (code !== 0) {
        reject(new HookError(`${bin} hook opencode exited with ${code}: ${stderr.trim()}`));
        return;
      }
      try {
        resolve(parseAnswer(stdout));
      } catch (err) {
        reject(err);
      }
    });
    child.stdin.end(JSON.stringify({ hook_event_name: moment, session_id: sessionID, cwd }));
  });
}
