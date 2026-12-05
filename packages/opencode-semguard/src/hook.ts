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
    // Don't wait for an exit/close callback to release a prompt. A checker (or
    // an inherited output pipe) can still be stuck when the deadline fires.
    const grouped = process.platform !== "win32";
    const child = spawn(bin, ["hook", "opencode"], { cwd, detached: grouped, stdio: "pipe" });
    let stdout = "";
    let stderr = "";
    let bytes = 0;
    const stop = (reason: string) => {
      clearTimeout(timer);
      reject(new HookError(`${bin} hook opencode ${reason}`));
      if (grouped && child.pid) {
        try { process.kill(-child.pid, "SIGKILL"); } catch { /* group already exited */ }
      } else {
        child.kill("SIGKILL");
      }
      child.stdin.destroy();
      child.stdout.destroy();
      child.stderr.destroy();
    };
    const timer = setTimeout(() => stop("stopped (budget 1000ms)"), 1000);
    const collect = (stream: "stdout" | "stderr", text: string) => {
      bytes += Buffer.byteLength(text);
      if (bytes > 1024 * 1024) stop("exceeded its output budget");
      else if (stream === "stdout") stdout += text;
      else stderr += text;
    };
    child.stdout.setEncoding("utf8").on("data", (text: string) => collect("stdout", text));
    child.stderr.setEncoding("utf8").on("data", (text: string) => collect("stderr", text));
    child.once("error", (err) => {
      clearTimeout(timer);
      reject(new HookError(`running ${bin}: ${err.message}`));
    });
    child.once("close", (code) => {
      clearTimeout(timer);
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
    // EPIPE/ENOENT on an already-exited checker's stdin must not crash OpenCode.
    child.stdin.on("error", () => {});
    child.stdin.end(JSON.stringify({ hook_event_name: moment, session_id: sessionID, cwd }));
  });
}
