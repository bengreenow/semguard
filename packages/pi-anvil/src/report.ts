// `anvil check --format json`, parsed into types the extension can trust, and the
// violations one report has that another doesn't.

export type Severity = "error" | "warning";

export type Binding = string | number;

/**
 * Whether a violation fails a check: `new` ones do (if errors); the base revision has the
 * `existing` ones, and the project's baseline accepts the `baselined` ones.
 */
export type Status = "new" | "existing" | "baselined";

export interface Violation {
  rule: string;
  severity: Severity;
  summary: string;
  file: string | null;
  line: number | null;
  status: Status;
  /** In the order the rule names them. */
  bindings: [string, Binding][];
}

export interface RuleInfo {
  name: string;
  severity: Severity;
  summary: string;
  help: string;
  path: string;
}

/** How `anvil server` answered: with a report it kept, or by checking. */
export type Answer = "reused" | "checked";

export interface Report {
  passed: boolean;
  violations: Violation[];
  rules: RuleInfo[];
  /** How long this check took: the server's answer, or the check in anvil's process. */
  totalMs: number;
  /** How the server answered, or null if anvil checked in its own process. */
  answer: Answer | null;
}

export class ReportError extends Error {}

function fail(what: string): never {
  throw new ReportError(`anvil check --format json: ${what}`);
}

function object(value: unknown, what: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) fail(`${what} is not an object`);
  return value as Record<string, unknown>;
}

function array(value: unknown, what: string): unknown[] {
  if (!Array.isArray(value)) fail(`${what} is not an array`);
  return value;
}

function string(value: unknown, what: string): string {
  if (typeof value !== "string") fail(`${what} is not a string`);
  return value;
}

function nullable<T>(value: unknown, parse: (value: unknown) => T): T | null {
  return value === null || value === undefined ? null : parse(value);
}

function number(value: unknown, what: string): number {
  if (typeof value !== "number") fail(`${what} is not a number`);
  return value;
}

function severity(value: unknown, what: string): Severity {
  if (value !== "error" && value !== "warning") fail(`${what} is not "error" or "warning"`);
  return value;
}

function status(value: unknown, what: string): Status {
  // Builds before baselines have no status: every violation was new.
  if (value === undefined) return "new";
  if (value !== "new" && value !== "existing" && value !== "baselined") {
    fail(`${what} is not "new", "existing" or "baselined"`);
  }
  return value;
}

function binding(value: unknown, what: string): Binding {
  if (typeof value !== "string" && typeof value !== "number") fail(`${what} is not a string or number`);
  return value;
}

/** Parses the JSON `anvil check --format json` prints. */
export function parseReport(text: string): Report {
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch (err) {
    fail(`not JSON (${(err as Error).message})`);
  }
  const report = object(json, "the report");
  const violations = array(report.violations, "violations").map((value, i) => {
    const v = object(value, `violations[${i}]`);
    const bindings = object(v.bindings, `violations[${i}].bindings`);
    return {
      rule: string(v.rule, `violations[${i}].rule`),
      severity: severity(v.severity, `violations[${i}].severity`),
      summary: string(v.summary, `violations[${i}].summary`),
      file: nullable(v.file, (file) => string(file, `violations[${i}].file`)),
      line: nullable(v.line, (line) => number(line, `violations[${i}].line`)),
      status: status(v.status, `violations[${i}].status`),
      bindings: Object.entries(bindings).map(
        ([name, value]): [string, Binding] => [name, binding(value, `violations[${i}].bindings.${name}`)],
      ),
    };
  });
  const rules = array(report.rules, "rules").map((value, i) => {
    const r = object(value, `rules[${i}]`);
    return {
      name: string(r.name, `rules[${i}].name`),
      severity: severity(r.severity, `rules[${i}].severity`),
      summary: string(r.summary, `rules[${i}].summary`),
      help: string(r.help, `rules[${i}].help`),
      path: string(r.path, `rules[${i}].path`),
    };
  });
  if (typeof report.passed !== "boolean") fail("passed is not a boolean");
  const timings = object(report.timings_ms, "timings_ms");
  // A report the server reused took as long as the server took to answer, not as long as
  // the check that computed it. Builds before the server have no `server`.
  const server = nullable(report.server, (value) => object(value, "server"));
  if (server === null) {
    return { passed: report.passed, violations, rules, totalMs: number(timings.total, "timings_ms.total"), answer: null };
  }
  const answer = server.answer;
  if (answer !== "reused" && answer !== "checked") fail(`server.answer is not "reused" or "checked"`);
  return { passed: report.passed, violations, rules, totalMs: number(server.took_ms, "server.took_ms"), answer };
}

/** The violations that count: those the project's baseline doesn't accept. */
export function live(violations: Violation[]): Violation[] {
  return violations.filter((v) => v.status === "new");
}

/** What a violation is about, apart from where it is: lines move when code above them changes. */
function identity(violation: Violation): string {
  const about = violation.bindings.filter(([name]) => name !== "File" && name !== "Line");
  return JSON.stringify([violation.rule, about]);
}

function site(violation: Violation): string {
  return `${identity(violation)}@${violation.file}:${violation.line}`;
}

/**
 * The violations `current` has that `baseline` doesn't. Two violations are the same when
 * they break the same rule about the same things (every binding but `File` and `Line`), so
 * moving code doesn't introduce a violation; a second one about the same things does.
 */
export function introduced(baseline: Violation[], current: Violation[]): Violation[] {
  const known = new Map<string, number>();
  for (const violation of baseline) known.set(identity(violation), (known.get(identity(violation)) ?? 0) + 1);
  const knownSites = new Set(baseline.map(site));

  const byIdentity = new Map<string, Violation[]>();
  for (const violation of current) {
    const group = byIdentity.get(identity(violation)) ?? [];
    group.push(violation);
    byIdentity.set(identity(violation), group);
  }
  const found: Violation[] = [];
  for (const [key, group] of byIdentity) {
    const excess = group.length - (known.get(key) ?? 0);
    if (excess <= 0) continue;
    // Of a group with new members, the new ones are likeliest those at sites not seen before.
    const ordered = [...group.filter((v) => !knownSites.has(site(v))), ...group.filter((v) => knownSites.has(site(v)))];
    found.push(...ordered.slice(0, excess));
  }
  return current.filter((violation) => found.includes(violation));
}

/** A violation as `anvil check` prints it. */
export function formatViolation(violation: Violation): string {
  const lines = [`${violation.severity}[${violation.rule}]: ${violation.summary}`];
  if (violation.file !== null) lines.push(`  --> ${violation.file}:${violation.line ?? 1}`);
  const shown = violation.bindings.filter(([name]) => name !== "File" && name !== "Line");
  if (shown.length > 0) lines.push(`   = ${shown.map(([name, value]) => `${name}: ${value}`).join(", ")}`);
  return lines.join("\n");
}

const SHOWN = 20;

/** What the agent is told: what it introduced, why each rule exists, and what to do. */
export function messageForAgent(violations: Violation[], rules: RuleInfo[]): string {
  const errors = violations.filter((v) => v.severity === "error");
  const warnings = violations.filter((v) => v.severity === "warning");
  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  const parts = [
    `anvil check: this run introduced ${count(errors.length, "violation")} of the project's rules. ` +
      "Fix them before you finish. If a rule is wrong for this change, say so instead of working around it.",
  ];
  const shown = [...errors, ...warnings].slice(0, SHOWN);
  parts.push(shown.map(formatViolation).join("\n\n"));
  const hidden = errors.length + warnings.length - shown.length;
  if (hidden > 0) parts.push(`... and ${hidden} more; run \`anvil check\` to see them all.`);
  if (warnings.length > 0) {
    parts.push(`The ${count(warnings.length, "warning")} don't fail the check; fix them if the fix is small.`);
  }
  const named = new Set(shown.map((v) => v.rule));
  const why = rules
    .filter((rule) => named.has(rule.name))
    .map((rule) => `${rule.name} (${rule.path}): ${rule.summary}${rule.help ? `\n${rule.help}` : ""}`);
  if (why.length > 0) parts.push(`Why these rules exist:\n\n${why.join("\n\n")}`);
  return parts.join("\n\n");
}
