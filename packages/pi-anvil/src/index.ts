// pi-anvil: when a run starts, records the project's anvil violations; when the run is
// about to settle, checks again and hands the agent the violations the run introduced, at
// most MAX_ATTEMPTS times, then tells the person.

import { existsSync } from "node:fs";
import { dirname, join } from "node:path";

import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";

import { introduced, live, messageForAgent, parseReport, type Report, ReportError } from "./report.ts";

const MAX_ATTEMPTS = 3;
const TIMEOUT_MS = 120_000;
const STATUS = "anvil";

/** What a check gave: a report, or why there is none. */
type Check = { kind: "report"; report: Report } | { kind: "failed"; message: string };

interface Run {
  root: string;
  baseline: Check;
  attempts: number;
}

/** The nearest directory from `start` up with an anvil.toml or an .anvil directory. */
export function findRoot(start: string): string | undefined {
  for (let dir = start; ; dir = dirname(dir)) {
    if (existsSync(join(dir, "anvil.toml")) || existsSync(join(dir, ".anvil"))) return dir;
    if (dirname(dir) === dir) return undefined;
  }
}

export default function (pi: ExtensionAPI) {
  // The binary; ANVIL_BIN points at a build that isn't on PATH.
  const bin = process.env.ANVIL_BIN ?? "anvil";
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
      ctx.ui.setStatus(STATUS, "anvil: can't check");
      return;
    }
    const errors = live(checked.report.violations).filter((v) => v.severity === "error").length;
    ctx.ui.setStatus(STATUS, errors === 0 ? undefined : `anvil: ${errors} error${errors === 1 ? "" : "s"}`);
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
    if (baseline.kind === "failed") tell(ctx, `anvil can't check this project, so this run won't be checked: ${baseline.message}`);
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
      // It checked when the run started, so the run broke it (a manifest, anvil.toml, a rule).
      content = `anvil check could run when this run started, and now can't. Fix what broke it:\n\n${current.message}`;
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
      tell(ctx, `anvil: this run still breaks the project's rules after ${run.attempts} attempts to fix it.`);
      return {
        entries: [...event.entries, { type: "custom_message", customType: "anvil", content, display: true, details }],
      };
    }
    run.attempts += 1;
    return {
      entries: [...event.entries, { type: "custom_message", customType: "anvil", content, display: true, details }],
      continue: true,
    };
  });

  pi.registerCommand("anvil", {
    description: "Run anvil check on this project",
    handler: async (_args, ctx) => {
      const root = findRoot(ctx.cwd);
      if (root === undefined) {
        ctx.ui.notify("No anvil.toml or .anvil directory here or above.", "info");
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
        `anvil: ${violations.length} violations (${errors} errors) from ${rules.length} rules, in ${Math.round(totalMs)}ms` +
          (checked.report.answer === "reused" ? " (unchanged since the last check)." : "."),
        errors === 0 ? "info" : "warning",
      );
    },
  });
}
