// The tables bench/defects.ts's results make: how fast each tool finds a defect after an
// edit, and which kinds of defect each can find at all.
//
//   node bench/defects-report.ts bench/results/<...>-defects-*.json... [--site <file>] [--readme <file>]
//
// Prints both as Markdown. With --site, also writes them as a TypeScript module the
// website renders, with where they came from; with --readme, puts the Markdown between the
// file's `<!-- defects:start -->` and `<!-- defects:end -->`.

import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { parseArgs } from "node:util";

import type { Category, Results } from "./defects.ts";

type Point = Results["points"][number];

const BENCH = dirname(new URL(import.meta.url).pathname);

/** Each tool as the tables name it, in the order they list them. */
const TOOLS: Record<string, string> = {
  semguard: "semguard",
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
 * expression; semguard matches what names resolve to.
 */
const LAYER_HOW: Record<string, string> = {
  semguard: "a project rule",
  eslint: "by path",
  oxlint: "by path",
  biome: "by path",
  ruff: "by path",
  swiftlint: "a regex",
};

type Seen = Record<string, { cell: Cell; how?: string }>;
const yes = (how?: string) => ({ cell: "yes" as const, how });
const some = (how: string) => ({ cell: "some" as const, how });
const no = (how?: string) => ({ cell: "no" as const, how });

/**
 * What a rule of each tool can see, which the benchmark doesn't measure: from each tool's
 * documentation, `--help` and rule list at the versions the benchmark ran.
 *
 * - semguard: its relations (`semguard facts`); types are as written (`ts:type`,
 *   `ts:binding_type`, parameters), and Rust's method calls by rust-analyzer's types
 *   (`rust:method_target`). It has no control-flow graph and fixes nothing.
 * - clippy: rustc's types, MIR, name resolution and `--fix`, a crate at a time.
 * - ESLint: code path analysis (no-unreachable, consistent-return), typescript-eslint's
 *   typed rules (no-floating-promises), import-x's module graph (no-cycle,
 *   no-unused-modules), `--suppress-all`, `--fix`.
 * - oxlint: `--type-aware`, no-unreachable, the import plugin, `--fix`; no baseline or
 *   suppressions file in `--help`.
 * - Biome: its own inference (noFloatingPromises), noUnreachable, its module graph
 *   (noImportCycles, noPrivateImports), `--changed`, GritQL plugins, `--write`.
 * - SwiftLint: `swiftlint analyze` rules from a build's log (unused_declaration,
 *   unused_import, typesafe_array_init), `--baseline`, regex `custom_rules`, `--fix`; its
 *   flow rules are style (fallthrough, implicit_return).
 * - Ruff: "local type inference" (8 rules say so), RET503 (a function's paths' returns),
 *   a file at a time; `--add-noqa`; "does not support custom or third-party rules" (FAQ).
 */
const SEES: { check: string; example: string; cells: Seen }[] = [
  {
    check: "Types",
    example: "what `x.save()` calls; an unawaited promise",
    cells: {
      semguard: some("as written; Rust's inferred, by rust-analyzer"),
      clippy: yes("rustc's"),
      eslint: yes("typescript-eslint"),
      oxlint: yes("--type-aware"),
      biome: some("its own inference"),
      swiftlint: some("analyze, from a build"),
      ruff: some("local inference"),
    },
  },
  {
    check: "Control flow",
    example: "unreachable code; a path that doesn't return",
    cells: {
      semguard: no("nesting and order only"),
      clippy: yes("MIR"),
      eslint: yes("code paths"),
      oxlint: yes(),
      biome: yes(),
      swiftlint: no("style only"),
      ruff: some("RET503"),
    },
  },
  {
    check: "Imports and exports, resolved",
    example: "what `import { x } from './a'` names",
    cells: {
      semguard: yes("to files and symbols"),
      clippy: yes("rustc's"),
      eslint: yes("import-x"),
      oxlint: yes("import plugin"),
      biome: yes("module graph"),
      swiftlint: some("analyze"),
      ruff: some("a file at a time"),
    },
  },
  {
    check: "Rules over many files",
    example: "unused exports; a layer; a cycle",
    cells: {
      semguard: yes("any, whole program"),
      clippy: some("a crate at a time"),
      eslint: some("import-x's rules"),
      oxlint: some("import plugin's"),
      biome: some("module graph's"),
      swiftlint: some("analyze's"),
      ruff: no(),
    },
  },
  {
    check: "The call graph, transitively",
    example: "nothing a handler calls reads the clock",
    cells: { semguard: yes(), clippy: no(), eslint: no(), oxlint: no(), biome: no(), swiftlint: no(), ruff: no() },
  },
  {
    check: "One rule for every language",
    example: "no module cycles, in every language",
    cells: { semguard: yes("all it reads"), clippy: no("one"), eslint: no("one"), oxlint: no("one"), biome: no("one"), swiftlint: no("one"), ruff: no("one") },
  },
  {
    check: "Only what a change introduced",
    example: "no new callers of `legacy`",
    cells: {
      semguard: some("baseline file"),
      clippy: no(),
      eslint: some("suppressions file"),
      oxlint: no(),
      biome: some("changed files"),
      swiftlint: some("baseline file"),
      ruff: some("noqa comments"),
    },
  },
  {
    check: "A rule of your own",
    example: "in your repo, checked with the rest",
    cells: {
      semguard: yes("Datalog, whole program"),
      clippy: no(),
      eslint: some("JS plugin, per file"),
      oxlint: some("JS plugin, per file"),
      biome: some("GritQL, per file"),
      swiftlint: some("regex, per file"),
      ruff: no(),
    },
  },
  {
    check: "Fixes what it finds",
    example: "`--fix`",
    cells: { semguard: no(), clippy: yes(), eslint: yes(), oxlint: yes(), biome: yes(), swiftlint: yes(), ruff: yes() },
  },
];

/** The files a language's tools read, by extension. */
const EXTENSIONS: Record<string, string[]> = {
  rust: [".rs"],
  typescript: [".ts", ".tsx", ".mts", ".cts"],
  swift: [".swift"],
  python: [".py"],
};

/** How many lines of code the target has in its language at its revision: from its checkout. */
function locOf(dir: string, rev: string, language: string): number | null {
  const listed = spawnSync("git", ["-C", join(dir), "ls-tree", "-r", "--name-only", rev], { encoding: "utf8", maxBuffer: 1 << 28 });
  if (listed.status !== 0) return null;
  const files = listed.stdout.split("\n").filter((path) => EXTENSIONS[language]!.some((ext) => path.endsWith(ext)));
  if (files.length === 0) return 0;
  const input = files.map((f) => `${rev}:${f}`).join("\n") + "\n";
  const blobs = spawnSync("git", ["-C", join(dir), "cat-file", "--batch"], { input, maxBuffer: 1 << 30 });
  if (blobs.status !== 0) return null;
  const buf = blobs.stdout;
  let total = 0;
  let offset = 0;
  while (offset < buf.length) {
    const nl = buf.indexOf(10, offset);
    if (nl === -1) break;
    const header = buf.subarray(offset, nl).toString("utf8");
    const size = Number(header.split(" ").pop());
    offset = nl + 1;
    if (!Number.isFinite(size)) break;
    const end = offset + size;
    for (let i = offset; i < end; i++) {
      if (buf[i] === 10) total++;
    }
    if (size > 0 && buf[end - 1] !== 10) total++;
    offset = end + 1;
  }
  return total;
}

type Cell = "yes" | "some" | "no" | "missed" | "n/a";

/** What a reader of the capability table needs to read it right. */
const NOTES = [
  "The linters keep a layer by path: a file glob and the text of an import, or a regex. semguard's rule is about what the names resolve to.",
];

interface Capability {
  check: string;
  example: string;
  cells: Seen;
}

interface Speed {
  target: string;
  language: string;
  /** Lines of code in its language, if its checkout is in bench/.targets/defects. */
  loc: number | null;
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
      const loc = locOf(join(BENCH, ".targets", "defects", target.name), target.rev, target.language);
      return { target: target.name, language: target.language, loc, warm: of("warm"), cold: of("cold") };
    }),
  );
}

function seconds(ms: number): string {
  return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
}

const MARK: Record<Cell, string> = { yes: "✓", some: "◐", no: "—", missed: "missed", "n/a": "" };

interface Provenance {
  sources: string[];
  commits: string[];
  dirty: boolean;
  machine: Results["machine"];
  generatedAt: string;
  loadAvg: number[];
  runs: number;
  tools: Record<string, string>;
}

function provenanceOf(results: Results[], sources: string[]): Provenance {
  const loads = results.flatMap((r) => r.points.map((p) => p.loadAvg[0]!));
  return {
    sources,
    commits: [...new Set(results.map((r) => r.commit))],
    dirty: results.some((r) => r.dirty),
    machine: results[0]!.machine,
    generatedAt: results.map((r) => r.generatedAt).sort()[0]!,
    loadAvg: [Math.min(...loads), Math.max(...loads)],
    runs: results[0]!.config.runs,
    tools: Object.assign({}, ...results.map((r) => r.tools)) as Record<string, string>,
  };
}

/**
 * The README's tables: how fast, then what each tool sees. The README is for people
 * deciding to use semguard, so it says where the numbers come from in a line and links no raw
 * data; the harness and the results are in `bench/`.
 */
function markdown(caps: Capability[], speed: Speed[], p: Provenance): string {
  const tools = Object.keys(TOOLS);
  const row = (c: Capability) =>
    `| ${c.check} | ${c.example} | ${tools.map((t) => [MARK[c.cells[t]!.cell], c.cells[t]!.how].filter(Boolean).join(", ")).join(" | ")} |`;
  const others = (times: Record<string, number>) =>
    Object.entries(times)
      .filter(([t]) => t !== "semguard")
      .map(([t, ms]) => `${TOOLS[t]} ${seconds(ms)}`)
      .join(", ");
  const lines = [
    "## How fast, after every edit",
    "",
    "The time from an edit to the report, with the whole project checked by each tool's rules for the defects planted below, its import-cycle rule too if it has one.",
    "",
    "| project | LOC | semguard | its language's linters |",
    "| --- | --: | --: | --- |",
    ...speed.map(
      (s) =>
        `| ${s.target} (${LANGUAGES[s.language]}) | ${s.loc?.toLocaleString("en-US") ?? ""} | ${s.warm.semguard ? seconds(s.warm.semguard) : ""} | ${others(s.warm)} |`,
    ),
    "",
    `Medians of ${p.runs} runs on an ${p.machine.cpu}, ${p.generatedAt.slice(0, 10)}.`,
    "",
    "## Built to complement your linters",
    "",
    `| check | example | ${tools.map((t) => TOOLS[t]).join(" | ")} |`,
    `| --- | --- | ${tools.map(() => ":-:").join(" | ")} |`,
    `| **What a rule can see** | | ${tools.map(() => "").join(" | ")} |`,
    ...SEES.map(row),
    `| **Defects planted in real projects** | | ${tools.map(() => "").join(" | ")} |`,
    ...caps.map(row),
    "",
    ...NOTES.map((note) => `- ${note}`),
  ];
  return lines.join("\n");
}

function main() {
  const { values, positionals } = parseArgs({ allowPositionals: true, options: { site: { type: "string" }, readme: { type: "string" } } });
  const results = positionals.map((path) => JSON.parse(readFileSync(path, "utf8")) as Results);
  for (const [i, r] of results.entries()) {
    if (r.schemaVersion !== 2) throw new Error(`${positionals[i]}: schema ${r.schemaVersion}, not 2`);
  }
  const caps = capabilities(results);
  const speed = speeds(results);
  const sources = positionals.map((p) => basename(p));
  const provenance = provenanceOf(results, sources);
  const tables = markdown(caps, speed, provenance);
  console.log(tables);
  if (values.readme) {
    const text = readFileSync(values.readme, "utf8");
    const [start, end] = ["<!-- defects:start -->", "<!-- defects:end -->"];
    const from = text.indexOf(start);
    const to = text.indexOf(end);
    if (from < 0 || to < from) throw new Error(`${values.readme} has no ${start} ... ${end}`);
    writeFileSync(values.readme, `${text.slice(0, from + start.length)}\n${tables}\n${text.slice(to)}`);
  }
  if (values.site) {
    const body = { provenance, tools: TOOLS, languages: LANGUAGES, sees: SEES, capabilities: caps, notes: NOTES, speed };
    writeFileSync(
      values.site,
      `// Generated by bench/defects-report.ts from ${sources.join(", ")}: don't edit.\n` +
        `import type { Benchmark } from './results.ts';\n\n` +
        `export const BENCHMARK: Benchmark = ${JSON.stringify(body, null, 2)};\n`,
    );
  }
}

main();
