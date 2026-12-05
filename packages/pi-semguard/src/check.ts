import { execFile } from "node:child_process";

import { parseReport, type Report } from "./report.ts";

// The automatic path is on the user's prompt/settle critical path. An explicit
// /semguard invocation can instead afford a cold check of a large project.
const AUTOMATIC_MS = 1000;
const MANUAL_MS = 120_000;

export type Check = { kind: "report"; report: Report } | { kind: "failed"; message: string };

export function check(bin: string, root: string, signal?: AbortSignal, mode: "automatic" | "manual" = "automatic"): Promise<Check> {
  return new Promise((resolve) => {
    const timeout = mode === "manual" ? MANUAL_MS : AUTOMATIC_MS;
    execFile(bin, ["--root", root, "check", "--format", "json"], {
      cwd: root, signal, timeout, killSignal: "SIGKILL", maxBuffer: 16 * 1024 * 1024,
    }, (err, stdout, stderr) => {
      if (err && err.code !== 1) {
        const message = err.killed ? `semguard check stopped (budget ${timeout}ms)` : stderr.trim() || err.message;
        resolve({ kind: "failed", message });
        return;
      }
      // 1 can mean a denied violation, not a failed checker. Only a valid report is actionable.
      try {
        resolve({ kind: "report", report: parseReport(stdout) });
      } catch (err) {
        resolve({ kind: "failed", message: stderr.trim() || String(err) });
      }
    });
  });
}
