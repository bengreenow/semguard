// pi-semguard: when a run starts, records the project's semguard violations; when the run is
// about to settle, checks again and hands the agent the violations the run introduced, at
// most MAX_ATTEMPTS times, then tells the person.

import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, dirname, join } from "node:path";

import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";

import { introduced, live, messageForAgent, parseReport, type Report, ReportError } from "./report.ts";

const MAX_ATTEMPTS = 3;
const TIMEOUT_MS = 120_000;
const STATUS = "semguard";

/** What a check gave: a report, or why there is none. */
type Check = { kind: "report"; report: Report } | { kind: "failed"; message: string };

interface Run {
  root: string;
  baseline: Check;
  attempts: number;
}

/** The nearest directory from `start` up with an semguard.toml or an .semguard directory. */
export function findRoot(start: string): string | undefined {
  for (let dir = start; ; dir = dirname(dir)) {
    if (existsSync(join(dir, "semguard.toml")) || existsSync(join(dir, ".semguard"))) return dir;
    if (dirname(dir) === dir) return undefined;
  }
}

/**
 * The `semguard` to run: `SEMGUARD_BIN` if it's set, else the one on `PATH`, else the one
 * `cargo install` puts in `~/.cargo/bin`, which isn't on the `PATH` of a pi started from
 * an app rather than a login shell.
 */
export function findBin(
  env: Record<string, string | undefined>,
  home: string,
  exists: (path: string) => boolean = existsSync,
): string {
  if (env.SEMGUARD_BIN) return env.SEMGUARD_BIN;
  const onPath = (env.PATH ?? "").split(delimiter).some((dir) => dir !== "" && exists(join(dir, "semguard")));
  if (onPath) return "semguard";
  const cargo = join(env.CARGO_HOME ?? join(home, ".cargo"), "bin", "semguard");
  return exists(cargo) ? cargo : "semguard";
}

export default function (pi: ExtensionAPI) {
  const bin = findBin(process.env, homedir());
  let run: Run | undefined;

  async function check(root: string, signal?: AbortSignal): Promise<Check> {
    const result = await pi.exec(bin, ["--root", root, "check", "--format", "json"], {
      cwd: root,
      timeout: TIMEOUT_MS,
      signal,
    });
    // 0: passed, 1: a rule that denies has a violation; both print a report.
    if (result.code !== 0 && result.code !== 1) {
      const why = result.killed ? "was stopped" : `exited with ${result.code}`;
      return { kind: "failed", message: `\`${bin} check\` ${why}: ${result.stderr.trim() || result.stdout.trim()}` };
    }
    try {
      return { kind: "report", report: parseReport(result.stdout) };
    } catch (err) {
      if (err instanceof ReportError) return { kind: "failed", message: err.message };
      throw err;
    }
  }

  function status(ctx: ExtensionContext, checked: Check) {
    if (!ctx.hasUI) return;
    if (checked.kind === "failed") {
      ctx.ui.setStatus(STATUS, "semguard: can't check");
      return;
    }
    const errors = live(checked.report.violations).filter((v) => v.severity === "error").length;
    ctx.ui.setStatus(STATUS, errors === 0 ? undefined : `semguard: ${errors} error${errors === 1 ? "" : "s"}`);
  }

  function tell(ctx: ExtensionContext, message: string) {
    if (ctx.hasUI) ctx.ui.notify(message, "warning");
  }

  pi.on("before_agent_start", async (_event, ctx) => {
    const root = findRoot(ctx.cwd);
    if (root === undefined) {
      run = undefined;
      return;
    }
    const baseline = await check(root, ctx.signal);
    if (baseline.kind === "failed") tell(ctx, `semguard can't check this project, so this run won't be checked: ${baseline.message}`);
    status(ctx, baseline);
    run = { root, baseline, attempts: 0 };
  });

  pi.on("agent_before_settle", async (event, ctx) => {
    if (run === undefined || run.baseline.kind === "failed" || event.outcome !== "completed") return;
    const current = await check(run.root, ctx.signal);
    status(ctx, current);

    let content: string;
    let details: unknown;
    if (current.kind === "failed") {
      // It checked when the run started, so the run broke it (a manifest, semguard.toml, a rule).
      content = `semguard check could run when this run started, and now can't. Fix what broke it:\n\n${current.message}`;
      details = { failed: current.message };
    } else {
      const found = introduced(run.baseline.report.violations, current.report.violations);
      if (!found.some((v) => v.severity === "error")) return;
      content = messageForAgent(found, current.report.rules);
      details = { violations: found };
    }

    // The message is a user-role entry, which is what lets pi continue: the run's context
    // ends with the assistant's reply until it's added, so event.context.canContinue is
    // false here, and pi checks again after every handler has proposed its entries.
    if (run.attempts >= MAX_ATTEMPTS) {
      tell(ctx, `semguard: this run still breaks the project's rules after ${run.attempts} attempts to fix it.`);
      return {
        entries: [...event.entries, { type: "custom_message", customType: "semguard", content, display: true, details }],
      };
    }
    run.attempts += 1;
    return {
      entries: [...event.entries, { type: "custom_message", customType: "semguard", content, display: true, details }],
      continue: true,
    };
  });

  pi.registerCommand("semguard", {
    description: "Run semguard check on this project",
    handler: async (_args, ctx) => {
      const root = findRoot(ctx.cwd);
      if (root === undefined) {
        ctx.ui.notify("No semguard.toml or .semguard directory here or above.", "info");
        return;
      }
      const checked = await check(root, ctx.signal);
      status(ctx, checked);
      if (checked.kind === "failed") {
        ctx.ui.notify(checked.message, "error");
        return;
      }
      const { rules, totalMs } = checked.report;
      const violations = live(checked.report.violations);
      const errors = violations.filter((v) => v.severity === "error").length;
      ctx.ui.notify(
        `semguard: ${violations.length} violations (${errors} errors) from ${rules.length} rules, in ${Math.round(totalMs)}ms` +
          (checked.report.answer === "reused" ? " (unchanged since the last check)." : "."),
        errors === 0 ? "info" : "warning",
      );
    },
  });
}
