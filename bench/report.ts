// Tables from bench/results: one row per target and scenario, in absolute milliseconds.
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
}

interface Results {
  schemaVersion: number;
  generatedAt: string;
  label: string;
  anvil: { commit: string; dirty: boolean };
  machine: { cpu: string; cores: number };
  points: { target: string; scenario: string; loadAvg?: number[]; runs: Run[] }[];
}

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[mid]! : (sorted[mid - 1]! + sorted[mid]!) / 2;
}

const ms = (value: number) => `${Math.round(value)}`;

function table(results: Results): string {
  const rows = [
    "| target | scenario | files (computed) | facts | wall p50 | wall min–max | extract p50 | derive p50 | evaluate p50 | max RSS p50 | load (1 min) | violations |",
    "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|",
  ];
  const coldDigest = new Map(
    results.points.filter((p) => p.scenario === "cold").map((p) => [p.target, p.runs[0]?.violationsDigest]),
  );
  for (const { target, scenario, loadAvg, runs } of results.points) {
    const p50 = (pick: (run: Run) => number) => median(runs.map(pick));
    const walls = runs.map((run) => run.wallMs);
    const rss = runs.every((run) => run.maxRssBytes !== null) ? `${Math.round(p50((run) => run.maxRssBytes!) / 2 ** 20)} MiB` : "–";
    const digests = new Set(runs.map((run) => run.violationsDigest));
    const cold = coldDigest.get(target);
    if (cold !== undefined) digests.add(cold);
    const first = runs[0]!;
    rows.push(
      `| ${target} | ${scenario} | ${first.files.total} (${p50((r) => r.files.computed)}) | ${first.facts} | ` +
        `${ms(p50((r) => r.wallMs))} ms | ${ms(Math.min(...walls))}–${ms(Math.max(...walls))} ms | ` +
        `${ms(p50((r) => r.timingsMs.extract))} ms | ${ms(p50((r) => r.timingsMs.derive))} ms | ` +
        `${ms(p50((r) => r.timingsMs.evaluate))} ms | ${rss} | ${loadAvg?.[0]?.toFixed(1) ?? "–"} | ${first.errors} errors${digests.size > 1 ? " (differ from cold)" : ""} |`,
    );
  }
  return rows.join("\n");
}

for (const path of process.argv.slice(2)) {
  const results = JSON.parse(readFileSync(path, "utf8")) as Results;
  if (results.schemaVersion !== 1) throw new Error(`${path}: schemaVersion ${results.schemaVersion} is not 1`);
  const runs = results.points[0]?.runs.length ?? 0;
  console.log(
    `### ${results.label}: ${basename(path)}\n\nanvil ${results.anvil.commit.slice(0, 7)}${results.anvil.dirty ? " (dirty)" : ""}, ` +
      `${results.machine.cpu} (${results.machine.cores} cores), ${runs} runs per point.\n`,
  );
  console.log(`${table(results)}\n`);
}
