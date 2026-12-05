import { expect, test } from 'bun:test';
import { BENCHMARK } from '../src/benchmark.ts';
import { WAVE_BENCHMARKS } from '../src/wave-benchmark.ts';

test('each published timing and LOC belong to the same measured project', async () => {
  const results = name => Bun.file(new URL(`../../../bench/results/2026-12-03-${name}-mac-studio.json`, import.meta.url)).json();
  const rows = new Map(WAVE_BENCHMARKS.map(row => [row.id, row]));
  const checked = new Set();
  function check(id, expected) {
    expect(rows.get(id)).toMatchObject(expected);
    checked.add(id);
  }
  for (const run of await Promise.all(['wave12', 'wave3', 'last5'].map(results))) {
    for (const r of run.results) {
      check(r.id, { repoFull: r.repo, loc: r.loc, files: r.files, sgMs: r.semguard.warmMedianMs,
        tool: r.incumbent.tool, toolMs: r.incumbent.warmMedianMs });
    }
  }
  for (const { id, repoFull, loc, tool, toolMs, sgMs } of (await results('spock-mojo')).targets) {
    check(id, { repoFull, loc, tool, toolMs, sgMs });
  }
  for (const [target, tool] of [['ripgrep', 'clippy'], ['swift-nio', 'swiftlint']]) {
    const r = BENCHMARK.speed.find(row => row.target === target);
    check(r.language, { repo: target, loc: r.loc, tool: BENCHMARK.tools[tool], toolMs: r.warm[tool], sgMs: r.warm.semguard });
  }
  expect(checked.size).toBe(WAVE_BENCHMARKS.length);
});
