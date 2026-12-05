import { spawn, type ChildProcess } from "node:child_process";

import { parseReport, type Report } from "./report.ts";

// The automatic path is on the user's prompt/settle critical path. An explicit
// /semguard invocation can instead afford a cold check of a large project.
const AUTOMATIC_MS = 1000;
const MANUAL_MS = 120_000;
const MAX_BYTES = 16 * 1024 * 1024;

export type Check = { kind: "report"; report: Report } | { kind: "failed"; message: string };
const failed = (message: string): Check => ({ kind: "failed", message });

function reportAtClose(code: number | null, stdout: Buffer[], stderr: Buffer[]): Check {
  const diagnostic = () => Buffer.concat(stderr).toString("utf8").trim();
  // 1 can mean a denied violation, not a failed checker. Only a valid report is actionable.
  if (code !== 0 && code !== 1) return failed(diagnostic() || `semguard check exited with ${code}`);
  try {
    return { kind: "report", report: parseReport(Buffer.concat(stdout).toString("utf8")) };
  } catch (err) {
    return failed(diagnostic() || String(err));
  }
}

function killChecker(child: ChildProcess): void {
  if (child.pid === undefined) return; // could not spawn
  if (process.platform !== "win32") {
    // The group can outlive its leader. Ordinary helpers keep this group;
    // semguard's intentionally persistent server starts in its own group.
    try { process.kill(-child.pid, "SIGKILL"); return; } catch { /* already gone, or try the direct child */ }
  }
  if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
}

export function check(bin: string, root: string, signal?: AbortSignal, mode: "automatic" | "manual" = "automatic"): Promise<Check> {
  if (signal?.aborted) return Promise.resolve(failed("semguard check cancelled"));
  return new Promise((resolve) => {
    const budget = mode === "manual" ? MANUAL_MS : AUTOMATIC_MS;
    const deadline = performance.now() + budget;
    const child = spawn(bin, ["--root", root, "check", "--format", "json"], {
      cwd: root, detached: process.platform !== "win32", stdio: ["ignore", "pipe", "pipe"],
    });
    const stdout: Buffer[] = [], stderr: Buffer[] = [];
    let bytes = 0;
    let settled = false;

    function finish(result: Check) {
      settled = true;
      clearTimeout(timer);
      signal?.removeEventListener("abort", abort);
      resolve(result);
    }
    function stop(reason: string) {
      if (settled) return;
      // Invalidate buffered output now. Do not wait for close: the checker may
      // have already exited with a valid report and left a helper on its pipes.
      finish(failed(reason));
      killChecker(child);
      child.stdout.destroy();
      child.stderr.destroy();
      child.unref();
    }
    const abort = () => stop("semguard check cancelled");
    const expired = () => stop(`semguard check stopped (budget ${budget}ms)`);
    const timer = setTimeout(expired, Math.max(0, deadline - performance.now()));

    function collect(into: Buffer[], chunk: Buffer) {
      if (settled) return;
      bytes += chunk.length;
      if (bytes > MAX_BYTES) stop("semguard check exceeded its output budget");
      else into.push(chunk);
    }
    for (const [pipe, chunks] of [[child.stdout, stdout], [child.stderr, stderr]] as const) {
      pipe.on("data", (chunk: Buffer) => collect(chunks, chunk));
      pipe.once("error", (err) => stop(`reading semguard check output: ${err.message}`));
    }
    child.once("error", (err) => stop(`running semguard check: ${err.message}`));
    child.once("close", (code) => {
      if (settled) return;
      if (performance.now() >= deadline) expired();
      else finish(reportAtClose(code, stdout, stderr));
    });
    signal?.addEventListener("abort", abort, { once: true });
    if (signal?.aborted) abort();
  });
}
