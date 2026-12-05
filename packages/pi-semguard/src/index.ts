// One baseline, one review per user prompt. Corrective work can settle without rechecking.

import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, join } from "node:path";

import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";

import { check, type Check } from "./check.ts";
import { configuredRoot } from "./project.ts";
import { introduced, live, messageForAgent, type Violation } from "./report.ts";

const STATUS = "semguard";

interface Run {
  root: string;
  baseline: Violation[];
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

  function clear(ctx: ExtensionContext) {
    if (ctx.hasUI) ctx.ui.setStatus(STATUS, undefined);
    run = undefined;
  }

  pi.on("before_agent_start", async (_event, ctx) => {
    const root = configuredRoot(ctx.cwd);
    if (root === undefined) {
      clear(ctx);
      return;
    }
    const baseline = await check(bin, root, ctx.signal);
    status(ctx, baseline);
    if (baseline.kind === "failed") {
      tell(ctx, `semguard can't check this project, so this run won't be checked: ${baseline.message}`);
      run = undefined;
      return;
    }
    run = { root, baseline: baseline.report.violations };
  });

  pi.on("agent_before_settle", async (event, ctx) => {
    const started = run;
    run = undefined; // consume before awaiting: repeated settle events cannot re-arm this review
    if (started === undefined || event.outcome !== "completed") return;
    if (configuredRoot(ctx.cwd) !== started.root) {
      clear(ctx);
      return;
    }
    const current = await check(bin, started.root, ctx.signal);
    status(ctx, current);
    if (current.kind === "failed") {
      // A missing binary, bad report or timeout is not evidence that the agent broke code.
      tell(ctx, `semguard couldn't finish checking this run: ${current.message}`);
      return;
    }
    const found = introduced(started.baseline, live(current.report.violations));
    if (!found.some((v) => v.severity === "error")) return;
    const content = messageForAgent(found, current.report.rules);
    const details = { violations: found };

    // A user-role custom entry admits the single correction before the agent settles.
    return {
      entries: [...event.entries, { type: "custom_message", customType: "semguard", content, display: true, details }],
      continue: true,
    };
  });

  pi.registerCommand("semguard", {
    description: "Run semguard check on this project",
    handler: async (_args, ctx) => {
      const root = configuredRoot(ctx.cwd);
      if (root === undefined) {
        ctx.ui.notify("No semguard.toml or .semguard/rules in this project. Run `semguard init` to enable it.", "info");
        return;
      }
      const checked = await check(bin, root, ctx.signal, "manual");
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
