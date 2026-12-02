/**
 * The benchmark's two tables: which kinds of defect each tool finds, and how fast. The
 * numbers are bench/defects-report.ts's, in ./benchmark.ts; this only renders them.
 */
import { esc } from './html.ts';

/** Whether a tool found a kind of defect: every one, some (no rule for the rest), none. */
export type Cell = 'yes' | 'some' | 'no' | 'missed' | 'n/a';

export interface Capability {
  check: string;
  example: string;
  cells: Record<string, { cell: Cell; how?: string }>;
}

export interface Benchmark {
  provenance: {
    sources: string[];
    commits: string[];
    dirty: boolean;
    machine: { platform: string; arch: string; cpu: string; cpus: number; memoryBytes: number };
    generatedAt: string;
    loadAvg: number[];
    runs: number;
    tools: Record<string, string>;
  };
  /** Each tool's name as the tables say it, by its id, in their order. */
  tools: Record<string, string>;
  languages: Record<string, string>;
  /** What a rule of each tool can see, from its documentation. */
  sees: Capability[];
  /** The defects planted in real projects, and whether each tool found them. */
  capabilities: Capability[];
  /** What a reader of the capability table needs to read it right. */
  notes: string[];
  speed: {
    target: string;
    language: string;
    files: number | null;
    warm: Record<string, number>;
    cold: Record<string, number>;
  }[];
}

/** The language each tool other than semguard checks. */
const TOOL_LANGUAGE: Record<string, string> = {
  clippy: 'Rust',
  eslint: 'TypeScript',
  oxlint: 'TypeScript',
  biome: 'TypeScript',
  swiftlint: 'Swift',
  ruff: 'Python',
};

/** `text`, escaped, with its `code` spans as code. */
function inline(text: string): string {
  return esc(text).replace(/`([^`]+)`/g, '<code>$1</code>');
}

function seconds(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
}

const MARKS: Record<Cell, { mark: string; says: string }> = {
  yes: { mark: '✓', says: 'finds it' },
  some: { mark: '◐', says: 'partly' },
  no: { mark: '—', says: 'no rule for it' },
  missed: { mark: 'missed', says: 'has a rule, missed it' },
  'n/a': { mark: '', says: 'not measured' },
};

export function capabilityTable(b: Benchmark): string {
  const tools = Object.keys(b.tools);
  const head = tools
    .map(
      (tool) =>
        `<th scope="col"${tool === 'semguard' ? ' class="us"' : ''}>${esc(b.tools[tool]!)}${TOOL_LANGUAGE[tool] ? `<small>${TOOL_LANGUAGE[tool]}</small>` : '<small>every language</small>'}</th>`,
    )
    .join('');
  const cell = (tool: string, { cell, how }: { cell: Cell; how?: string }) => {
    const { mark, says } = MARKS[cell];
    return `<td class="${cell}${tool === 'semguard' ? ' us' : ''}"><span aria-hidden="true">${mark}</span><span class="sr">${says}</span>${how ? `<small>${esc(how)}</small>` : ''}</td>`;
  };
  const rows = (group: Capability[]) =>
    group
      .map(
        (row) =>
          `<tr><th scope="row">${esc(row.check)}<small>${inline(row.example)}</small></th>${tools.map((tool) => cell(tool, row.cells[tool]!)).join('')}</tr>`,
      )
      .join('\n');
  const group = (title: string, source: string) =>
    `<tr class="group"><th scope="rowgroup" colspan="${tools.length + 1}">${esc(title)}<small>${esc(source)}</small></th></tr>`;
  return `<div class="scroll"><table class="caps">
<thead><tr><th scope="col">Check</th>${head}</tr></thead>
<tbody>
${group('What a rule can see', "from each tool's documentation, help and rule list")}
${rows(b.sees)}
</tbody>
<tbody>
${group('Defects planted in real projects', 'measured: each found, or no rule or setting that can find it')}
${rows(b.capabilities)}
</tbody>
</table></div>`;
}

export function speedTable(b: Benchmark): string {
  const rows = b.speed
    .map((row) => {
      const others = Object.keys(row.warm)
        .filter((tool) => tool !== 'semguard')
        .map(
          (tool) =>
            `<span class="tool">${esc(b.tools[tool]!)} ${seconds(row.warm[tool]!)}${row.cold[tool] ? `<small>${seconds(row.cold[tool])} cold</small>` : ''}</span>`,
        )
        .join('');
      const semguard = row.warm.semguard
        ? `${seconds(row.warm.semguard)}${row.cold.semguard ? `<small>${seconds(row.cold.semguard)} cold</small>` : ''}`
        : '';
      return `<tr><th scope="row">${esc(row.target)}<small>${esc(b.languages[row.language]!)}</small></th><td class="num">${row.files?.toLocaleString('en-US') ?? ''}</td><td class="num us">${semguard}</td><td class="others">${others}</td></tr>`;
    })
    .join('\n');
  return `<div class="scroll"><table class="speed">
<thead><tr><th scope="col">Project</th><th scope="col" class="num">Files</th><th scope="col" class="num us">semguard</th><th scope="col">Its language's linters</th></tr></thead>
<tbody>
${rows}
</tbody>
</table></div>`;
}

/** How much faster semguard was than one tool on one project, between edits. */
export interface Speedup {
  target: string;
  tool: string;
  semguard: number;
  other: number;
  /** `other / semguard`. */
  times: number;
}

/**
 * semguard's largest speedups between edits, at most one per tool (so they span languages), the
 * largest first, and only where semguard was at least 1.5 times as fast: what the page leads
 * with, from the same runs as the table.
 */
export function speedups(b: Benchmark, count: number): Speedup[] {
  const best = new Map<string, Speedup>();
  for (const row of b.speed) {
    const semguard = row.warm.semguard;
    if (!semguard) continue;
    for (const [tool, other] of Object.entries(row.warm)) {
      const times = other / semguard;
      if (tool === 'semguard' || times < 1.5) continue;
      if (times > (best.get(tool)?.times ?? 0)) best.set(tool, { target: row.target, tool, semguard, other, times });
    }
  }
  return [...best.values()].sort((a, b) => b.times - a.times).slice(0, count);
}

/** A speedup as the page says it: rounded down, so it never says more than was measured. */
function times(n: number): string {
  return `${(Math.floor(n * 10) / 10).toFixed(1)}×`;
}

/** The speedups the page leads with. */
export function speedupList(b: Benchmark, count: number): string {
  const items = speedups(b, count)
    .map(
      (s) =>
        `<li><b>${times(s.times)}</b><span>faster than ${esc(b.tools[s.tool]!)} on ${esc(s.target)}</span><small>${seconds(s.semguard)} against ${seconds(s.other)}</small></li>`,
    )
    .join('');
  return `<ul class="speedups">${items}</ul>`;
}

/** Where the numbers come from, in a sentence. */
export function provenance(b: Benchmark): string {
  const p = b.provenance;
  const day = p.generatedAt.slice(0, 10);
  const memory = Math.round(p.machine.memoryBytes / 2 ** 30);
  const load = p.loadAvg.map((n) => n.toFixed(1)).join(' to ');
  const versions = Object.entries(p.tools)
    .map(([, version]) => version)
    .join(', ');
  return `Medians of ${p.runs} runs (3 cold), each one edit and then the whole project checked, on an ${esc(p.machine.cpu)} (${p.machine.cpus} cores, ${memory} GB) at load ${load}, ${day}, semguard at <code>${esc(p.commits.map((c) => c.slice(0, 7)).join(', '))}</code>. ${esc(versions)}. The harness and every run's raw data: <code>bench/defects.ts</code> and <code>bench/results/</code>.`;
}
