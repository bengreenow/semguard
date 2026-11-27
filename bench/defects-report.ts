// The tables bench/defects.ts's results make: how fast each tool finds a defect after an
// edit, and which kinds of defect each can find at all.
//
//   node bench/defects-report.ts bench/results/<...>-defects-*.json... [--site <file>]
//
// Prints both as Markdown. With --site, also writes them as a TypeScript module the
// website renders, with where they came from.

import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { parseArgs } from "node:util";

import type { Category, Results } from "./defects.ts";

type Point = Results["points"][number];

const BENCH = dirname(new URL(import.meta.url).pathname);

/** Each tool as the tables name it, in the order they list them. */
const TOOLS: Record<string, string> = {
  anvil: "anvil",
  clippy: "clippy",
  eslint: "ESLint",
  oxlint: "oxlint",
  biome: "Biome",
  swiftlint: "SwiftLint",
  ruff: "Ruff",
};

const LANGUAGES: Record<string, string> = { rust: "Rust", typescript: "TypeScript", swift: "Swift", python: "Python" };

/** The capability table's rows: each category, as a reader asks about it, with an example. */
const CATEGORIES: { category: Category; check: string; example: string }[] = [
  { category: "pattern", check: "A pattern in one file", example: "`dbg!(n)`, `console.log(n)`, `x!`, `except:`" },
  { category: "commented-out", check: "Commented-out code", example: "`// buffer.resize(capacity, 0);`" },
  { category: "narration", check: "A comment that narrates a change", example: "`// Changed this to use the new buffer instead of the old one.`" },
  { category: "placeholder", check: "A stubbed function (Python)", example: "`def charge(order): pass`" },
  { category: "cycle", check: "Modules that import each other", example: "`a` imports `b`, `b` imports `a`" },
  { category: "layer", check: "A layer that depends on the one above it", example: "`core` calls into `http`" },
  { category: "reach", check: "What a function reaches through others", example: "a handler → `core.settings()` → `os.environ`" },
];

/**
 * How each tool was configured for the `layer` defects, where it wasn't its own rule
 * (bench/defects.ts): the others match a file's path and an import's text, or a regular
 * expression; anvil matches what names resolve to.
 */
const LAYER_HOW: Record<string, string> = {
  anvil: "a project rule",
  eslint: "by path",
  oxlint: "by path",
  biome: "by path",
  ruff: "by path",
  swiftlint: "a regex",
};

/** What the tool offers for a rule of a project's own, from its documentation. */
const OWN_RULES: Record<string, string> = {
  anvil: "Datalog, whole program",
  clippy: "none",
  eslint: "JS plugin, per file",
  oxlint: "JS plugin, per file",
  biome: "GritQL, per file",
  swiftlint: "regex, per file",
  ruff: "none",
};

/** The files a language's tools read, by extension. */
const EXTENSIONS: Record<string, string[]> = {
  rust: [".rs"],
  typescript: [".ts", ".tsx", ".mts", ".cts"],
  swift: [".swift"],
  python: [".py"],
};

/** How many of the target's files, at its revision, are its language's: from its checkout. */
function filesOf(dir: string, rev: string, language: string): number | null {
  const listed = spawnSync("git", ["-C", join(dir), "ls-tree", "-r", "--name-only", rev], { encoding: "utf8", maxBuffer: 1 << 28 });
  if (listed.status !== 0) return null;
  return listed.stdout.split("\n").filter((path) => EXTENSIONS[language]!.some((ext) => path.endsWith(ext))).length;
}

type Cell = "yes" | "some" | "no" | "missed" | "n/a";

interface Capability {
  check: string;
  example: string;
  cells: Record<string, { cell: Cell; how?: string }>;
}

interface Speed {
  target: string;
  language: string;
  /** Its language's files, if its checkout is in bench/.targets/defects. */
  files: number | null;
  /** Each tool's median wall time over its runs on the `pattern` defects it found, in ms. */
  warm: Record<string, number>;
  cold: Record<string, number>;
}

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid]! : (sorted[mid - 1]! + sorted[mid]!) / 2;
}

function capabilities(results: Results[]): Capability[] {
  const points = results.flatMap((r) => r.points.filter((p) => p.scenario === "warm"));
  const categoryOf = new Map(results.flatMap((r) => r.defects.map((d) => [d.id, d.category] as const)));
  const toolLanguages = new Map<string, Set<string>>();
  const languageOf = new Map(results.flatMap((r) => r.targets.map((t) => [t.name, t.language] as const)));
  for (const p of points) {
    const languages = toolLanguages.get(p.tool) ?? new Set();
    languages.add(languageOf.get(p.target)!);
    toolLanguages.set(p.tool, languages);
  }
  return CATEGORIES.map(({ category, check, example }) => {
    const cells: Capability["cells"] = {};
    for (const tool of Object.keys(TOOLS)) {
      const mine = points.filter((p) => p.tool === tool && categoryOf.get(p.defect) === category);
      cells[tool] = { cell: cellOf(mine) };
      if (category === "layer" && cells[tool].cell === "yes") cells[tool].how = LAYER_HOW[tool];
    }
    return { check, example, cells };
  });
}

/** Whether `points`, one tool's of one category, found it: every one, some, or none. */
function cellOf(points: Point[]): Cell {
  if (points.length === 0) return "n/a";
  const found = points.filter((p) => p.runs.every((r) => r.found)).length;
  if (points.some((p) => p.rule !== null && !p.runs.every((r) => r.found))) return "missed";
  if (found === points.length) return "yes";
  return found === 0 ? "no" : "some";
}

function speeds(results: Results[]): Speed[] {
  const categoryOf = new Map(results.flatMap((r) => r.defects.map((d) => [d.id, d.category] as const)));
  return results.flatMap((r) =>
    r.targets.map((target) => {
      const of = (scenario: "warm" | "cold") => {
        const times: Record<string, number> = {};
        const points = r.points.filter((p) => p.target === target.name && p.scenario === scenario && categoryOf.get(p.defect) === "pattern");
        for (const tool of Object.keys(TOOLS)) {
          const runs = points.filter((p) => p.tool === tool).flatMap((p) => p.runs.filter((run) => run.found));
          if (runs.length > 0) times[tool] = median(runs.map((run) => run.wallMs));
        }
        return times;
      };
      const files = filesOf(join(BENCH, ".targets", "defects", target.name), target.rev, target.language);
      return { target: target.name, language: target.language, files, warm: of("warm"), cold: of("cold") };
    }),
  );
}

function seconds(ms: number): string {
  return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
}

const MARK: Record<Cell, string> = { yes: "✓", some: "some", no: "—", missed: "missed", "n/a": "" };

function markdown(caps: Capability[], speed: Speed[], sources: string[]): string {
  const tools = Object.keys(TOOLS);
  const lines = [
    "### What each tool finds",
    "",
    `| check | example | ${tools.map((t) => TOOLS[t]).join(" | ")} |`,
    `| --- | --- | ${tools.map(() => ":-:").join(" | ")} |`,
    ...caps.map((c) => `| ${c.check} | ${c.example} | ${tools.map((t) => [MARK[c.cells[t]!.cell], c.cells[t]!.how].filter(Boolean).join(", ")).join(" | ")} |`),
    `| A rule of your own | | ${tools.map((t) => OWN_RULES[t]).join(" | ")} |`,
    "",
    "### How fast each finds a defect after an edit",
    "",
    "| project | files | anvil | other tools | first run (cold): anvil | other tools |",
    "| --- | --: | --: | --- | --: | --- |",
    ...speed.map((s) => {
      const others = (times: Record<string, number>) =>
        Object.entries(times)
          .filter(([t]) => t !== "anvil")
          .map(([t, ms]) => `${TOOLS[t]} ${seconds(ms)}`)
          .join(", ");
      return `| ${s.target} (${LANGUAGES[s.language]}) | ${s.files?.toLocaleString("en-US") ?? ""} | ${s.warm.anvil ? seconds(s.warm.anvil) : ""} | ${others(s.warm)} | ${s.cold.anvil ? seconds(s.cold.anvil) : ""} | ${others(s.cold)} |`;
    }),
    "",
    `From ${sources.join(", ")}.`,
  ];
  return lines.join("\n");
}

function main() {
  const { values, positionals } = parseArgs({ allowPositionals: true, options: { site: { type: "string" } } });
  const results = positionals.map((path) => JSON.parse(readFileSync(path, "utf8")) as Results);
  for (const [i, r] of results.entries()) {
    if (r.schemaVersion !== 2) throw new Error(`${positionals[i]}: schema ${r.schemaVersion}, not 2`);
  }
  const caps = capabilities(results);
  const speed = speeds(results);
  const sources = positionals.map((p) => basename(p));
  console.log(markdown(caps, speed, sources));
  if (values.site) {
    const first = results[0]!;
    const provenance = {
      sources,
      commits: [...new Set(results.map((r) => r.commit))],
      dirty: results.some((r) => r.dirty),
      machine: first.machine,
      generatedAt: results.map((r) => r.generatedAt).sort()[0],
      loadAvg: [Math.min(...results.flatMap((r) => r.points.map((p) => p.loadAvg[0]!))), Math.max(...results.flatMap((r) => r.points.map((p) => p.loadAvg[0]!)))],
      runs: first.config.runs,
      tools: Object.assign({}, ...results.map((r) => r.tools)) as Record<string, string>,
    };
    const body = { provenance, tools: TOOLS, languages: LANGUAGES, ownRules: OWN_RULES, capabilities: caps, speed };
    writeFileSync(
      values.site,
      `// Generated by bench/defects-report.ts from ${sources.join(", ")}: don't edit.\n` +
        `import type { Benchmark } from './results.ts';\n\n` +
        `export const BENCHMARK: Benchmark = ${JSON.stringify(body, null, 2)};\n`,
    );
  }
}

main();
