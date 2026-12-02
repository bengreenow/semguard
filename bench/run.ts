// Times `semguard check --format json`, the operation pi-semguard runs twice per agent run, on real
// workspaces, in the states a check meets: a cold cache, a warm one, a new worktree of a
// cached project, and one edited file; in its own process, and through `semguard server`.
// Writes bench/results/<run>.json after every point.
//
//   node bench/run.ts [--semguard target/release/semguard] [--target NAME]... [--runs N] [--label L]

import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { arch, cpus, loadavg, platform, tmpdir, totalmem } from "node:os";
import { dirname, join, resolve } from "node:path";
import { parseArgs } from "node:util";

const SCHEMA_VERSION = 2;
const BENCH = dirname(new URL(import.meta.url).pathname);
const REPO = resolve(BENCH, "..");

/**
 * A workspace to check: semguard itself, a repository pinned to a revision, or a local checkout
 * at a revision (a private repository, copied where the harness can change it).
 */
interface Target {
  name: string;
  url?: string;
  rev?: string;
  /** A local checkout at `rev`: measured where it is, skipped where it isn't. */
  path?: string;
  /** The rules it's checked with, under bench/, if it has none of its own. */
  rules?: string;
  /** The file the `edit` scenario changes, relative to the target's root. */
  edit: string;
}

const TARGETS: Target[] = [
  { name: "semguard", edit: "crates/semguard-lang-rust/src/resolve.rs" },
  {
    name: "ripgrep",
    url: "https://github.com/BurntSushi/ripgrep.git",
    rev: "4a51093f78bfbef86d89275f4916fd6b6039fe9e",
    edit: "crates/core/flags/defs.rs",
  },
  {
    name: "rust-analyzer",
    url: "https://github.com/rust-lang/rust-analyzer.git",
    rev: "9c74e78e01d7cd31663f4ecf71e65b1cc4b9ccb8",
    edit: "crates/hir-def/src/lib.rs",
  },
  // TypeScript (RFD0004): APFS copies of Cloudflare's repositories, which aren't public.
  {
    name: "artifacts",
    path: "/tmp/ts-targets/artifacts",
    rev: "965b284582e6fe2e690e5e9b11d6e3c22d432994",
    rules: "rules-ts",
    edit: "apps/worker/src/index.ts",
  },
  {
    name: "stratus",
    path: "/tmp/ts-targets/stratus",
    rev: "1e3987c68da6dae340af71be9d7ac9e26572570e",
    rules: "rules-ts",
    edit: "src/apps/a11y-oxlint-dashboard/src/lib/formatters.ts",
  },
];

type Scenario = "cold" | "no-cache" | "cached" | "worktree" | "edit" | "server-cached" | "server-edit" | "server-settled";
const SCENARIOS: Scenario[] = ["cold", "no-cache", "cached", "worktree", "edit", "server-cached", "server-edit", "server-settled"];

/** How long the server may take to check an edit by itself. */
const SETTLE_TIMEOUT_MS = 30_000;

interface Run {
  wallMs: number;
  exit: number;
  maxRssBytes: number | null;
  timingsMs: { extract: number; derive: number; evaluate: number; total: number };
  files: { total: number; by_stat: number; by_content: number; computed: number };
  symbols: number;
  facts: number;
  errors: number;
  warnings: number;
  /** The violations, hashed: the same tree must give the same ones in every scenario. */
  violationsDigest: string;
  /** How the server answered (`reused`, `checked`), or null if checked in the process. */
  answer: string | null;
  /** server-settled: from the edit to the server's own check of it ending. */
  settledMs: number | null;
}

interface Point {
  target: string;
  scenario: Scenario;
  /** The machine's 1, 5 and 15 minute load averages when the point started. */
  loadAvg: number[];
  runs: Run[];
  /** The server's resident set size after the runs, for server scenarios. */
  serverRssBytes: number | null;
}

function git(args: string[], cwd: string): string {
  return execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
}

/** The target's checkout: semguard's own tree, or a clone at the pinned revision. */
function checkout(target: Target): string {
  if (target.path !== undefined) {
    if (git(["rev-parse", "HEAD"], target.path) !== target.rev) throw new Error(`${target.path} is not at ${target.rev}`);
    // Its semguard.toml is the harness's: the same rules wherever it's measured.
    writeFileSync(
      join(target.path, "semguard.toml"),
      `[project]\nid = "bench-${target.name}"\n\n[rules]\ndir = ${JSON.stringify(join(BENCH, target.rules ?? "rules"))}\n`,
    );
    return target.path;
  }
  if (target.url === undefined || target.rev === undefined) return REPO;
  const dir = join(BENCH, ".targets", target.name);
  if (!existsSync(join(dir, ".git"))) {
    mkdirSync(dir, { recursive: true });
    git(["init", "-q"], dir);
    git(["fetch", "-q", "--depth", "1", target.url, target.rev], dir);
    git(["checkout", "-q", "FETCH_HEAD"], dir);
  }
  if (git(["rev-parse", "HEAD"], dir) !== target.rev) throw new Error(`${dir} is not at ${target.rev}`);
  // A project without rules of its own is checked with bench/rules.
  const config = join(dir, "semguard.toml");
  if (!existsSync(config)) {
    writeFileSync(config, `[rules]\ndir = ${JSON.stringify(join(BENCH, "rules"))}\nwarn = ["single-impl-trait"]\n`);
  }
  return dir;
}

function check(semguard: string, root: string, home: string, server: boolean, flags: string[] = []): Run {
  const timeArgs = platform() === "darwin" ? ["-l"] : ["-v"];
  const started = process.hrtime.bigint();
  const child = spawnSync("/usr/bin/time", [...timeArgs, semguard, ...flags, "--root", root, "check", "--format", "json"], {
    env: { ...process.env, SEMGUARD_HOME: home, SEMGUARD_SERVER: server ? "on" : "off" },
    encoding: "utf8",
    maxBuffer: 1 << 30,
  });
  const wallMs = Number(process.hrtime.bigint() - started) / 1e6;
  const exit = child.status ?? -1;
  if (exit !== 0 && exit !== 1) throw new Error(`semguard check exited with ${exit}: ${child.stderr}`);
  if (server && child.stderr.includes("semguard: server:")) {
    throw new Error(`the server didn't answer: ${child.stderr}`);
  }
  const report = JSON.parse(child.stdout);
  // Builds before the server have no `server` in their report.
  const served = (report.server ?? null) !== null;
  if (server !== served) throw new Error(`asked the server: ${server}, answered by it: ${served}`);
  const rss = /(\d+)\s+maximum resident set size/.exec(child.stderr) ?? /Maximum resident set size \(kbytes\): (\d+)/.exec(child.stderr);
  const maxRssBytes = rss === null ? null : Number(rss[1]) * (platform() === "darwin" ? 1 : 1024);
  return {
    wallMs,
    exit,
    maxRssBytes,
    timingsMs: report.timings_ms,
    files: report.files,
    symbols: report.symbols,
    facts: report.facts,
    errors: report.counts.errors,
    warnings: report.counts.warnings,
    violationsDigest: createHash("sha256").update(JSON.stringify(report.violations)).digest("hex").slice(0, 16),
    answer: report.server?.answer ?? null,
    settledMs: null,
  };
}

/** Naps `ms` without spinning: this harness is synchronous. */
function nap(ms: number) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

/** Waits for the server's log to say, after byte `from`, that it checked a change itself. */
function waitForWatcher(log: string, from: number) {
  const deadline = Date.now() + SETTLE_TIMEOUT_MS;
  while (!readFileSync(log).subarray(from).toString("utf8").includes("by=watcher")) {
    if (Date.now() > deadline) throw new Error(`the server didn't check the edit in ${SETTLE_TIMEOUT_MS}ms`);
    nap(2);
  }
}

function size(path: string): number {
  return existsSync(path) ? statSync(path).size : 0;
}

/** The running server's resident set size, and stops it. */
function stopServer(semguard: string, home: string): number | null {
  const env = { ...process.env, SEMGUARD_HOME: home };
  const status = spawnSync(semguard, ["server", "status"], { env, encoding: "utf8" }).stdout;
  const pid = /, pid (\d+),/.exec(status)?.[1];
  const rss = pid === undefined ? "" : spawnSync("ps", ["-o", "rss=", "-p", pid], { encoding: "utf8" }).stdout.trim();
  spawnSync(semguard, ["server", "stop"], { env });
  return rss === "" ? null : Number(rss) * 1024;
}

/** Build outputs a worktree doesn't have: a `target` or `node_modules` path segment. */
const SKIPPED = /\/(target|node_modules)(\/|$)/;

/** Runs one scenario `runs` times, each from the state the scenario names. */
function measure(semguard: string, target: Target, root: string, scenario: Scenario, runs: number): Omit<Point, "target" | "scenario" | "loadAvg"> {
  const scratch = mkdtempSync(join(tmpdir(), `semguard-bench-${target.name}-`));
  const warmHome = join(scratch, "warm-home");
  const server = scenario.startsWith("server-");
  // Unmeasured: fills the cache and the stat index, and starts the server.
  check(semguard, root, warmHome, server);
  const log = join(warmHome, "server.log");
  const results: Run[] = [];
  let serverRssBytes: number | null = null;
  const edited = (i: number, during: () => void) => {
    const file = join(root, target.edit);
    const original = readFileSync(file);
    try {
      appendFileSync(file, `\n// semguard bench edit ${Date.now()}-${i}\n`);
      during();
    } finally {
      writeFileSync(file, original);
    }
  };
  try {
    for (let i = 0; i < runs; i++) {
      switch (scenario) {
        case "cold":
          results.push(check(semguard, root, join(scratch, `cold-home-${i}`), false));
          rmSync(join(scratch, `cold-home-${i}`), { recursive: true, force: true });
          break;
        case "no-cache":
          // Nothing read or written: TypeScript's facts kept in memory instead of the fact database.
          results.push(check(semguard, root, join(scratch, `cold-home-${i}`), false, ["--no-cache"]));
          break;
        case "cached":
        case "server-cached":
          results.push(check(semguard, root, warmHome, server));
          break;
        case "worktree": {
          // A copy at a new path has no stat index yet, but every file's content is cached.
          const copy = join(scratch, `worktree-${i}`);
          cpSync(root, copy, { recursive: true, filter: (src) => !SKIPPED.test(src.slice(root.length)) });
          results.push(check(semguard, copy, warmHome, false));
          rmSync(copy, { recursive: true, force: true });
          break;
        }
        case "edit":
          edited(i, () => results.push(check(semguard, root, warmHome, false)));
          break;
        case "server-edit":
          // Asked at once: the request finds the change before the server's watcher does.
          edited(i, () => results.push(check(semguard, root, warmHome, true)));
          check(semguard, root, warmHome, true); // unmeasured: the tree restored
          break;
        case "server-settled":
          // Asked once the server has checked the edit by itself, as after an agent's turn.
          edited(i, () => {
            const from = size(log);
            const edit = process.hrtime.bigint();
            waitForWatcher(log, from);
            const settledMs = Number(process.hrtime.bigint() - edit) / 1e6;
            results.push({ ...check(semguard, root, warmHome, true), settledMs });
          });
          check(semguard, root, warmHome, true); // unmeasured: the tree restored
          break;
      }
      const last = results[results.length - 1]!;
      console.log(
        `  ${target.name} ${scenario} #${i + 1}: ${last.wallMs.toFixed(0)}ms wall, ` +
          `computed ${last.files.computed}/${last.files.total}, ${last.errors} errors` +
          (last.answer === null ? "" : `, ${last.answer}`) +
          (last.settledMs === null ? "" : `, settled in ${last.settledMs.toFixed(0)}ms`),
      );
    }
  } finally {
    if (server) serverRssBytes = stopServer(semguard, warmHome);
    rmSync(scratch, { recursive: true, force: true });
  }
  return { runs: results, serverRssBytes };
}

function save(path: string, data: unknown) {
  writeFileSync(`${path}.tmp`, `${JSON.stringify(data, null, 2)}\n`);
  renameSync(`${path}.tmp`, path);
}

function main() {
  const { values } = parseArgs({
    options: {
      semguard: { type: "string", default: join(REPO, "target/release/semguard") },
      target: { type: "string", multiple: true },
      scenario: { type: "string", multiple: true },
      runs: { type: "string", default: "5" },
      label: { type: "string", default: "run" },
      // The commit `--semguard` was built from, when it isn't this checkout's HEAD.
      commit: { type: "string" },
    },
  });
  const semguard = resolve(values.semguard);
  const runs = Number(values.runs);
  const targets = TARGETS.filter((t) => values.target === undefined || values.target.includes(t.name)).filter((t) => {
    const here = t.path === undefined || existsSync(t.path);
    if (!here) console.log(`skipping ${t.name}: no checkout at ${t.path}`);
    return here;
  });
  const scenarios = SCENARIOS.filter((s) => values.scenario === undefined || values.scenario.includes(s));
  if (!Number.isInteger(runs) || runs < 1) throw new Error("--runs must be a positive integer");

  const generatedAt = new Date().toISOString();
  const resultsDir = join(BENCH, "results");
  mkdirSync(resultsDir, { recursive: true });
  const path = join(resultsDir, `${generatedAt.replace(/[:.]/g, "-")}-${values.label}.json`);
  const semguardVersion = execFileSync(semguard, ["--version"], { encoding: "utf8" }).trim();
  const results = {
    schemaVersion: SCHEMA_VERSION,
    generatedAt,
    label: values.label,
    semguard: {
      version: semguardVersion,
      commit: values.commit ?? git(["rev-parse", "HEAD"], REPO),
      dirty: values.commit === undefined && git(["status", "--porcelain", "--untracked-files=no"], REPO) !== "",
      binary: semguard,
      binaryModified: statSync(semguard).mtime.toISOString(),
      rustc: execFileSync("rustc", ["--version"], { encoding: "utf8" }).trim(),
    },
    machine: {
      platform: platform(),
      arch: arch(),
      cpu: cpus()[0]?.model ?? "unknown",
      cores: cpus().length,
      memoryBytes: totalmem(),
      loadAvg: loadavg(),
    },
    config: {
      runs,
      targets: targets.map(({ name, rev, edit, rules }) => ({ name, rev: rev ?? "self", edit, rules: rules ?? "rules" })),
      scenarios,
    },
    notes:
      "Each run is one `semguard check --format json` process, timed wall-clock by the harness (process.hrtime) " +
      "around /usr/bin/time, whose max RSS is recorded. Stage timings are semguard's own. Before each point, one " +
      "unmeasured check fills a fresh cache. cold: an empty SEMGUARD_HOME per run. no-cache: `--no-cache`, " +
      "nothing read from or written to a cache (TypeScript facts in memory, not the fact database). cached: the warm cache, tree " +
      "unchanged. worktree: a copy of the tree at a new path (no stat index; every file's content cached). edit: " +
      "one line appended to `edit`, restored after. server-*: through `semguard server` (SEMGUARD_SERVER=on, off " +
      "otherwise), started by the unmeasured check and stopped after the point; max RSS is the client's, " +
      "serverRssBytes the server's after the runs. server-cached: tree unchanged. server-edit: checked at once " +
      "after the edit. server-settled: checked once the server's log says it checked the edit itself " +
      "(settledMs: from the edit). External targets without an semguard.toml use bench/rules; local ones " +
      "(TypeScript copies of private repositories) get an semguard.toml naming their `rules` directory.",
    targets: targets.map((t) => ({ name: t.name, rev: t.rev ?? "self", url: t.url ?? null, path: t.path ?? null })),
    points: [] as Point[],
  };
  for (const target of targets) {
    const root = checkout(target);
    for (const scenario of scenarios) {
      console.log(`${target.name} ${scenario}`);
      const loadAvg = loadavg();
      results.points.push({ target: target.name, scenario, loadAvg, ...measure(semguard, target, root, scenario, runs) });
      save(path, results);
    }
  }
  console.log(`wrote ${path}`);
}

main();
