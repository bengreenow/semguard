// Running `semguard hook opencode`: the same JSON Claude Code and Codex hooks send, and the
// answer they read, parsed into what the plugin does next.

import { execFile } from "node:child_process";

import { configuredRoot } from "./project.ts";

/** The moments of a turn `semguard hook` answers, by the names Claude Code gives them. */
export type Moment = "UserPromptSubmit" | "Stop";

/** What `semguard hook` says: send the agent back with `reason`, tell the person, or nothing. */
export type Answer =
  | { kind: "continue"; reason: string }
  | { kind: "tell"; message: string }
  | { kind: "nothing" };

export class HookError extends Error {}

/** Minimum host version of this plugin, not the version of the imported SDK. */
export function supportsReview(version: string | undefined): boolean {
  const match = /^v?(\d+)\.(\d+)\./.exec(version ?? "");
  return match !== null && (Number(match[1]) > 2 || (Number(match[1]) === 2 && Number(match[2]) >= 3));
}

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
    // A corrective synthetic message belongs to this prompt; it must be able
    // to go idle without spawning another checker, even with an older binary.
    if (moment === "UserPromptSubmit" && answer.kind === "nothing") {
      this.roots.set(sessionID, root);
    }
    return answer;
  }
}

/** Runs `bin hook opencode` for `moment` of the session's turn, in `cwd`. */
export function runHook(bin: string, moment: Moment, sessionID: string, cwd: string): Promise<Answer> {
  return new Promise((resolve, reject) => {
    // This is on the prompt/idle critical path. A checker that ignores TERM
    // must not hold the session open, even if it never reads the hook input.
    const timeout = 1000;
    const child = execFile(bin, ["hook", "opencode"], {
      cwd, timeout, killSignal: "SIGKILL", maxBuffer: 1024 * 1024,
    }, (err, stdout, stderr) => {
      if (err) {
        const why = err.killed ? `stopped (budget ${timeout}ms)` : `exited with ${err.code}: ${stderr.trim() || err.message}`;
        reject(new HookError(`${bin} hook opencode ${why}`));
        return;
      }
      try {
        resolve(parseAnswer(stdout));
      } catch (err) {
        reject(err);
      }
    });
    // EPIPE/ENOENT while writing to a checker that already exited must not
    // become an unhandled stream error in the host. execFile reports its exit.
    child.stdin?.on("error", () => {});
    child.stdin?.end(JSON.stringify({ hook_event_name: moment, session_id: sessionID, cwd }));
  });
}
