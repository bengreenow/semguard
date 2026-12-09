import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { findBin } from "./index.ts";
import { configuredRoot } from "./project.ts";
import { introduced, live, messageForAgent, parseReport, ReportError, type Violation } from "./report.ts";

function violation(rule: string, from: string, line: number, severity: "error" | "warning" = "error"): Violation {
  return {
    rule,
    severity,
    summary: `${rule} summary`,
    file: "src/lib.rs",
    line,
    status: "new",
    bindings: [
      ["From", from],
      ["To", "std::env::var"],
      ["File", "src/lib.rs"],
      ["Line", line],
    ],
  };
}

const json = JSON.stringify({
  passed: false,
  violations: [
    {
      rule: "env-chokepoint",
      severity: "error",
      summary: "Only config reads the environment.",
      file: "src/lib.rs",
      line: 6,
      bindings: { From: "demo::port", To: "std::env::var", File: "src/lib.rs", Line: 6 },
    },
  ],
  counts: { errors: 1, warnings: 0 },
  rules: [
    {
      name: "env-chokepoint",
      severity: "error",
      summary: "Only config reads the environment.",
      help: "Ask config.",
      path: ".semguard/rules/env-chokepoint.dl",
    },
  ],
  timings_ms: { extract: 1, derive: 1, evaluate: 1, total: 3 },
});

test("a report parses, keeping the bindings in order", () => {
  const report = parseReport(json);
  assert.equal(report.passed, false);
  assert.equal(report.totalMs, 3);
  assert.equal(report.answer, null);
  assert.deepEqual(report.violations.map((v) => v.bindings.map(([name]) => name)), [["From", "To", "File", "Line"]]);
  assert.deepEqual(report.rules.map((rule) => rule.path), [".semguard/rules/env-chokepoint.dl"]);
});

test("an agent gets the matched source and range instead of an internal expression ID", () => {
  const raw = JSON.parse(json);
  const diagnostic = {
    rule: "order", severity: "error", summary: "Pass a comparator.",
    file: "cards.ts", line: 56, file_scoped: true, bindings: { Call: "cards.ts~f1~e56" },
    span: { start: { line: 56, column: 10 }, end: { line: 56, column: 40 }, snippet: "cards.originals(second).sort()" },
  };
  raw.violations = [diagnostic];
  const report = parseReport(JSON.stringify(raw));
  const message = messageForAgent(report.violations, []);
  assert.ok(message.includes("cards.ts:56:10-56:40  error[order]\n  cards.originals(second).sort()\n  Pass a comparator."));
  assert.ok(!message.includes("~f1~e56"));
  diagnostic.span.end.column = 9;
  assert.throws(() => parseReport(JSON.stringify(raw)), ReportError);
  raw.violations = [{ ...diagnostic, span: undefined }];
  const fallback = messageForAgent(parseReport(JSON.stringify(raw)).violations, []);
  assert.ok(fallback.includes("cards.ts:56") && !fallback.includes("~f1~e56"));
});

test("a report the server reused took as long as the server's answer", () => {
  const served = { ...JSON.parse(json), server: { answer: "reused", waited_ms: 0, took_ms: 0.5 } };
  const report = parseReport(JSON.stringify(served));
  assert.equal(report.answer, "reused");
  assert.equal(report.totalMs, 0.5);
  assert.equal(parseReport(JSON.stringify({ ...served, server: null })).totalMs, 3);
  assert.throws(() => parseReport(JSON.stringify({ ...served, server: { answer: "maybe" } })), /server\.answer/);
});

test("a baselined violation parses, and doesn't count", () => {
  const report = JSON.parse(json);
  report.violations.push({ ...report.violations[0], line: 9, status: "baselined" });
  const violations = parseReport(JSON.stringify(report)).violations;
  assert.deepEqual(violations.map((v) => v.status), ["new", "baselined"], "a build before baselines: new");
  assert.deepEqual(live(violations).map((v) => v.line), [6]);
  report.violations[1].status = "accepted";
  assert.throws(() => parseReport(JSON.stringify(report)), /violations\[1\]\.status/);
});

test("a report that isn't one is an error that says what's wrong", () => {
  assert.throws(() => parseReport("not json"), ReportError);
  assert.throws(() => parseReport(JSON.stringify({ passed: true, violations: [{}], rules: [] })), /violations\[0\]/);
});

test("a violation that only moved is not introduced", () => {
  assert.deepEqual(introduced([violation("env", "a::f", 3)], [violation("env", "a::f", 9)]), []);
});

test("a violation about something else is introduced", () => {
  const added = violation("env", "a::g", 4);
  assert.deepEqual(introduced([violation("env", "a::f", 3)], [violation("env", "a::f", 3), added]), [added]);
});

test("a second violation about the same things is introduced, at its new site", () => {
  const added = violation("env", "a::f", 12);
  assert.deepEqual(introduced([violation("env", "a::f", 3)], [violation("env", "a::f", 3), added]), [added]);
});

test("baselined duplicates cannot hide an added violation with the same identity", () => {
  const unbound = (line: number, status: Violation["status"]): Violation => ({
    ...violation("r", "", line), bindings: [], status,
  });
  const start = [unbound(1, "baselined"), unbound(2, "baselined")];
  for (const now of [
    [unbound(1, "baselined"), unbound(2, "baselined"), unbound(7, "new")],
    [unbound(1, "new"), unbound(2, "baselined"), unbound(7, "baselined")],
  ]) {
    assert.deepEqual(introduced(start, now).map(v => v.line), [7], "choose sites independently of arbitrary baseline labels");
  }
  assert.deepEqual(introduced(start, [unbound(1, "baselined"), unbound(7, "baselined")]), []);
});

test("the introduced count is capped by the current unbaselined count", () => {
  const start = [violation("r", "a", 1)];
  const now = [violation("r", "a", 1), violation("r", "a", 2), violation("r", "a", 3)];
  now[0]!.status = "baselined";
  now[1]!.status = "baselined";
  assert.equal(introduced(start, now).length, 1);
  now[2]!.status = "baselined";
  assert.deepEqual(introduced(start, now), []);
  assert.deepEqual(introduced([], [now[0]!]), []);
});

test("a fixed violation introduces nothing", () => {
  assert.deepEqual(introduced([violation("env", "a::f", 3)], []), []);
});

test("the agent is told what it broke and why the rule exists", () => {
  const report = parseReport(json);
  const message = messageForAgent(report.violations, report.rules);
  assert.match(message, /introduced 1 violation of the project's rules/);
  assert.match(message, /error\[env-chokepoint\]: Only config reads the environment\.\n  --> src\/lib\.rs:6\n   = From: demo::port, To: std::env::var/);
  assert.match(message, /env-chokepoint \(\.semguard\/rules\/env-chokepoint\.dl\): Only config reads the environment\.\nAsk config\./);
});

test("a baseline alone does not opt in, but config or custom rules do", () => {
  const root = mkdtempSync(join(tmpdir(), "pi-semguard-"));
  const subdir = join(root, "src");
  mkdirSync(join(root, ".semguard"));
  mkdirSync(subdir);
  writeFileSync(join(root, ".git"), "gitdir: elsewhere");
  writeFileSync(join(root, ".semguard", "baseline.json"), "{}");
  assert.equal(configuredRoot(subdir), undefined);
  mkdirSync(join(root, ".semguard", "rules"));
  assert.equal(configuredRoot(subdir), root);
  writeFileSync(join(subdir, ".git"), "gitdir: elsewhere");
  assert.equal(configuredRoot(subdir), undefined);
  writeFileSync(join(subdir, "semguard.toml"), "");
  assert.equal(configuredRoot(subdir), subdir);
});

test("semguard is SEMGUARD_BIN, else the one on PATH, else cargo's", () => {
  const at = (...paths: string[]) => (path: string) => paths.includes(path);
  assert.equal(findBin({ SEMGUARD_BIN: "/x/semguard", PATH: "/bin" }, "/h", at("/bin/semguard")), "/x/semguard");
  assert.equal(findBin({ PATH: "/usr/bin:/bin" }, "/h", at("/bin/semguard", "/h/.cargo/bin/semguard")), "semguard");
  assert.equal(findBin({ PATH: "/usr/bin:/bin" }, "/h", at("/h/.cargo/bin/semguard")), "/h/.cargo/bin/semguard");
  assert.equal(findBin({ PATH: "/bin", CARGO_HOME: "/c" }, "/h", at("/c/bin/semguard")), "/c/bin/semguard");
  assert.equal(findBin({ PATH: "/bin" }, "/h", at()), "semguard");
});
