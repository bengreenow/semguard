// Tables from bench/results: one row per target and scenario, in absolute milliseconds. For
// a check the server answered, the stage timings are those of the check it answered with,
// which for a `reused` answer ran before the request.
//
//   node bench/report.ts bench/results/<run>.json...

import { readFileSync } from "node:fs";
import { basename } from "node:path";

interface Run {
  wallMs: number;
  maxRssBytes: number | null;
  timingsMs: { extract: number; derive: number; evaluate: number; total: number };
  files: { total: number; computed: number; by_content: number };
  symbols: number;
  facts: number;
  errors: number;
  violationsDigest: string;
  /** Schema 2. */
  answer?: string | null;
  settledMs?: number | null;
}

interface Results {
  schemaVersion: number;
  generatedAt: string;
  label: string;
  semguard: { commit: string; dirty: boolean };
  machine: { cpu: string; cores: number };
  points: { target: string; scenario: string; loadAvg?: number[]; runs: Run[]; serverRssBytes?: number | null }[];
}

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[mid]! : (sorted[mid - 1]! + sorted[mid]!) / 2;
}

const ms = (value: number) => `${Math.round(value)}`;

function table(results: Results): string {
  const rows = [
    "| target | scenario | files (computed) | facts | wall p50 | wall min–max | extract p50 | derive p50 | evaluate p50 | max RSS p50 | server | load (1 min) | violations |",
    "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---:|---|",
  ];
  const coldDigest = new Map(
    results.points.filter((p) => p.scenario === "cold").map((p) => [p.target, p.runs[0]?.violationsDigest]),
  );
  const mib = (bytes: number) => `${Math.round(bytes / 2 ** 20)} MiB`;
  for (const { target, scenario, loadAvg, runs, serverRssBytes } of results.points) {
    const p50 = (pick: (run: Run) => number) => median(runs.map(pick));
    const walls = runs.map((run) => run.wallMs);
    const rss = runs.every((run) => run.maxRssBytes !== null) ? mib(p50((run) => run.maxRssBytes!)) : "–";
    // How the server answered, how long the edit took to settle, and the server's RSS.
    const answers = new Map<string, number>();
    for (const run of runs) if (run.answer) answers.set(run.answer, (answers.get(run.answer) ?? 0) + 1);
    const settled = runs.every((run) => typeof run.settledMs === "number") ? `, settled ${ms(p50((r) => r.settledMs!))} ms` : "";
    const server =
      answers.size === 0
        ? "–"
        : [...answers].map(([answer, count]) => `${answer} ${count}/${runs.length}`).join(", ") +
          settled +
          (typeof serverRssBytes === "number" ? `, ${mib(serverRssBytes)}` : "");
    const digests = new Set(runs.map((run) => run.violationsDigest));
    const cold = coldDigest.get(target);
    if (cold !== undefined) digests.add(cold);
    const first = runs[0]!;
    rows.push(
      `| ${target} | ${scenario} | ${first.files.total} (${p50((r) => r.files.computed)}) | ${first.facts} | ` +
        `${ms(p50((r) => r.wallMs))} ms | ${ms(Math.min(...walls))}–${ms(Math.max(...walls))} ms | ` +
        `${ms(p50((r) => r.timingsMs.extract))} ms | ${ms(p50((r) => r.timingsMs.derive))} ms | ` +
        `${ms(p50((r) => r.timingsMs.evaluate))} ms | ${rss} | ${server} | ${loadAvg?.[0]?.toFixed(1) ?? "–"} | ${first.errors} errors${digests.size > 1 ? " (differ from cold)" : ""} |`,
    );
  }
  return rows.join("\n");
}

for (const path of process.argv.slice(2)) {
  const results = JSON.parse(readFileSync(path, "utf8")) as Results;
  if (results.schemaVersion !== 1 && results.schemaVersion !== 2) {
    throw new Error(`${path}: schemaVersion ${results.schemaVersion} is not 1 or 2`);
  }
  const runs = results.points[0]?.runs.length ?? 0;
  console.log(
    `### ${results.label}: ${basename(path)}\n\nsemguard ${results.semguard.commit.slice(0, 7)}${results.semguard.dirty ? " (dirty)" : ""}, ` +
      `${results.machine.cpu} (${results.machine.cores} cores), ${runs} runs per point.\n`,
  );
  console.log(`${table(results)}\n`);
}
