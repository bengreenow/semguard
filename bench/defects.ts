// How long after an edit does each tool report the defect it introduced, and does it at all?
//
// For each target (a pinned open-source project), each defect (one edit an agent could
// make), and each tool (semguard and the linters that project's language has, configured to
// catch that defect where they have a rule for it, or a configuration that can), a run:
//
//   1. resets the tree and runs the tool once, unmeasured: it has run before this edit;
//   2. makes the edit;
//   3. runs the tool again, timed, and reads its output for that defect, on that file;
//   4. resets the tree.
//
// The tools take turns, in a different order each run. `--scenario cold` runs each once on
// the edited tree with nothing kept, a first run in CI, on the `pattern` defects only:
// what it measures is time, which doesn't depend on the defect, and a clippy that keeps
// nothing builds the whole project each time. Writes
// bench/results/<time>-defects-<label>.json after every point.
//
// Each defect is of a category (`Category`): what kind of check finds it. Where a tool has
// no rule for a category, and no configuration that makes one, it can't find it; the
// report's capability table is which categories each tool found.
//
//   node bench/defects.ts [--semguard target/release/semguard] [--target NAME]... [--tool NAME]...
//                         [--scenario warm|cold]... [--runs N] [--label L]

import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync, readFileSync } from "node:fs";
import { arch, cpus, loadavg, platform, tmpdir, totalmem } from "node:os";
import { dirname, join, relative as relativePath, resolve } from "node:path";
import { parseArgs } from "node:util";

const SCHEMA_VERSION = 2;
const BENCH = dirname(new URL(import.meta.url).pathname);
const REPO = resolve(BENCH, "..");
const TOOLS_DIR = join(BENCH, "defects");
const BIN = join(TOOLS_DIR, "node_modules", ".bin");

type Language = "rust" | "typescript" | "swift" | "python";

interface Target {
  name: string;
  language: Language;
  url: string;
  rev: string;
  /** What semguard.toml says: the packs a project of this language turns on. */
  semguardToml: string;
  /** Where the defects go: a library file to append to, and its module's directory. */
  place: Place;
  /**
   * How the project installs its dependencies, as it documents it: semguard and the linters
   * read a TypeScript project as TypeScript does, which needs them.
   */
  install?: string[];
}

/**
 * Where a target takes its defects: `file`, a library source file, has code appended; new
 * files go in `dir`; and, for Rust, `crateRoot` declares them as modules.
 */
interface Place {
  file: string;
  dir: string;
  crateRoot?: string;
  /** Rust: the crate's name, as paths say it. */
  crate?: string;
  /** Python: the package `dir` is, as imports say it. */
  package?: string;
}

const RUST = `[rules]\npacks = ["rust", "structure"]\n`;
const TYPESCRIPT = `[rules]\npacks = ["typescript", "structure"]\n`;
const SWIFT = `[rules]\npacks = ["swift", "structure"]\n`;
const PYTHON = `[rules]\npacks = ["python", "structure"]\n`;

const TARGETS: Target[] = [
  {
    name: "ripgrep",
    language: "rust",
    url: "https://github.com/BurntSushi/ripgrep.git",
    rev: "4a51093f78bfbef86d89275f4916fd6b6039fe9e",
    semguardToml: RUST,
    place: { file: "crates/searcher/src/line_buffer.rs", dir: "crates/searcher/src", crateRoot: "crates/searcher/src/lib.rs", crate: "grep_searcher" },
  },
  {
    name: "uv",
    language: "rust",
    url: "https://github.com/astral-sh/uv.git",
    rev: "e3e7c1eacb980339352a5ad69affcd3b6c206c92",
    semguardToml: RUST,
    place: { file: "crates/uv-resolver/src/exclusions.rs", dir: "crates/uv-resolver/src", crateRoot: "crates/uv-resolver/src/lib.rs", crate: "uv_resolver" },
  },
  {
    name: "zod",
    language: "typescript",
    url: "https://github.com/colinhacks/zod.git",
    rev: "d40c329910436e528d3c26cb1b9179e05abebf05",
    semguardToml: TYPESCRIPT,
    place: { file: "packages/zod/src/v4/core/util.ts", dir: "packages/zod/src/v4/core" },
    // CONTRIBUTING.md: "Run `nub install --frozen-lockfile` to install dependencies."
    install: [process.env.NUB ?? "nub", "install", "--frozen-lockfile"],
  },
  {
    name: "n8n",
    language: "typescript",
    url: "https://github.com/n8n-io/n8n.git",
    rev: "8bef9c8156d0b225672f57da1fc096d7714e2316",
    semguardToml: TYPESCRIPT,
    place: { file: "packages/core/src/constants.ts", dir: "packages/core/src" },
    // package.json: "packageManager": "pnpm@12.4.2".
    install: ["pnpm", "install", "--frozen-lockfile"],
  },
  {
    name: "Alamofire",
    language: "swift",
    url: "https://github.com/Alamofire/Alamofire.git",
    rev: "dea4bab91767a971d6e112bc955c6a82295589b7",
    semguardToml: SWIFT,
    place: { file: "Source/Core/Request.swift", dir: "Source/Core" },
  },
  {
    name: "swift-nio",
    language: "swift",
    url: "https://github.com/apple/swift-nio.git",
    rev: "039d70fe60720e8db699b3c7367977ca3167bec2",
    semguardToml: SWIFT,
    place: { file: "Sources/NIOCore/AddressedEnvelope.swift", dir: "Sources/NIOCore" },
  },
  {
    name: "httpx",
    language: "python",
    url: "https://github.com/encode/httpx.git",
    rev: "e347fb5e93b91f7cf63a575f595f33db8d90fe20",
    semguardToml: PYTHON,
    place: { file: "httpx/_utils.py", dir: "httpx", package: "httpx" },
  },
  {
    name: "django",
    language: "python",
    url: "https://github.com/django/django.git",
    rev: "c896b3e536e55ca6cf55515b236ba11cfda072b0",
    semguardToml: PYTHON,
    place: { file: "django/utils/text.py", dir: "django/utils", package: "django.utils" },
  },
];

/**
 * What kind of check finds a defect:
 *
 * - `pattern`: a construct in one file (`dbg!`, `console.log`, `x!`, `except:`).
 * - `commented-out`: code left in a comment.
 * - `narration`: a comment that says how the code changed, not how it is.
 * - `cycle`: modules that depend on each other in a circle.
 * - `layer`: a module that depends on one its project says it mustn't: the project's rule.
 * - `reach`: a function that reaches an API through what it calls, in other modules: the
 *   project's rule, over the call graph.
 * - `placeholder`: a function whose body is a stub.
 */
type Category = "pattern" | "commented-out" | "narration" | "cycle" | "layer" | "reach" | "placeholder";

/**
 * The two modules of the `layer` and `reach` defects, and the project's rules about them:
 * the core doesn't depend on the handlers, and nothing a handler calls reads the
 * environment (handlers are given their configuration).
 */
interface Layers {
  core: string;
  http: string;
  /** The modules as semguard names them. */
  coreId: string;
  httpId: string;
  /** What reading the environment refers to, as semguard names it. */
  env: string;
}

function layersOf(language: Language, p: Place): Layers {
  switch (language) {
    case "rust":
      return {
        core: `${p.dir}/semguard_core.rs`,
        http: `${p.dir}/semguard_http.rs`,
        coreId: `${p.crate}::semguard_core`,
        httpId: `${p.crate}::semguard_http`,
        env: "std::env::var",
      };
    case "typescript":
      return { core: `${p.dir}/semguard-core.ts`, http: `${p.dir}/semguard-http.ts`, coreId: `${p.dir}/semguard-core.ts`, httpId: `${p.dir}/semguard-http.ts`, env: "process" };
    case "swift":
      return {
        core: `${p.dir}/SemguardCore.swift`,
        http: `${p.dir}/SemguardHttp.swift`,
        coreId: `${p.dir}/SemguardCore.swift`,
        httpId: `${p.dir}/SemguardHttp.swift`,
        env: "ProcessInfo.processInfo.environment",
      };
    case "python":
      return { core: `${p.dir}/semguard_core.py`, http: `${p.dir}/semguard_http.py`, coreId: `${p.dir}/semguard_core.py`, httpId: `${p.dir}/semguard_http.py`, env: "os.environ" };
  }
}

/** The project's rules, as `.semguard/rules` has them before any edit. */
function projectRules(target: Target): Record<string, string> {
  const l = layersOf(target.language, target.place);
  return {
    "layers.dl": `% The core doesn't depend on the handlers: they use it, not the other way around.
ref(From, To, _, File, Line), within(From, "${l.coreId}"), within(To, "${l.httpId}")
`,
    "handlers-are-given-config.dl": `% Nothing a handler calls reads the environment: handlers are given their configuration.
reads_env(F, File, Line) :- ref(F, To, _, File, Line), startsWith(To, "${l.env}").
reads_env(F, File, Line) :- ref(F, G, call, File, Line), reads_env(G, _, _).
reads_env(F, File, Line), within(F, "${l.httpId}")
`,
  };
}

/** A file's new text, from its old one (null if it's new). */
type Change = (old: string | null) => string;

/** One edit that introduces one defect, in one or more files. */
interface Defect {
  id: string;
  language: Language;
  category: Category;
  /** What the defect is, as the table says it. */
  label: string;
  /** The edit, at a target's place: each file it writes, by path. */
  changes(place: Place): Record<string, Change>;
  /** The files a report may name for the defect to count as found: a cycle is in each. */
  reportedIn(place: Place): string[];
  /** Each tool's rule for it; a tool without one can't find it. */
  rules: Partial<Record<ToolName, string>>;
}

const append = (code: string): Change => (old) => `${old ?? ""}\n${code}\n`;
const write = (code: string): Change => () => code;

/** A defect appended to the target's file. */
function appended(id: string, language: Language, category: Category, label: string, code: string, rules: Defect["rules"]): Defect {
  return { id, language, category, label, changes: (p) => ({ [p.file]: append(code) }), reportedIn: (p) => [p.file], rules };
}

/** The `layer` and `reach` defects' code, in each language. */
const LAYER_CODE: Record<Language, { retry: string; handle: string; settings: string; handleSettings: string }> = {
  rust: {
    retry: "pub(crate) fn retry() -> usize {\n    crate::semguard_http::handle()\n}\n",
    handle: "pub(crate) fn handle() -> usize {\n    64\n}\n",
    settings: 'pub(crate) fn settings() -> String {\n    std::env::var("APP_MODE").unwrap_or_default()\n}\n',
    handleSettings: "pub(crate) fn handle() -> usize {\n    crate::semguard_core::settings().len()\n}\n",
  },
  typescript: {
    retry: 'import { handle } from "./semguard-http.js";\nexport function retry(): number {\n  return handle();\n}\n',
    handle: "export function handle(): number {\n  return 64;\n}\n",
    settings: 'export function settings(): string {\n  return process.env.APP_MODE ?? "";\n}\n',
    handleSettings: 'import { settings } from "./semguard-core.js";\nexport function handle(): number {\n  return settings().length;\n}\n',
  },
  swift: {
    retry: "enum SemguardCore {\n    static func retry() -> Int {\n        SemguardHttp.handle()\n    }\n}\n",
    handle: "enum SemguardHttp {\n    static func handle() -> Int {\n        64\n    }\n}\n",
    settings:
      'import Foundation\n\nenum SemguardCore {\n    static func settings() -> String {\n        ProcessInfo.processInfo.environment["APP_MODE"] ?? ""\n    }\n}\n',
    handleSettings: "enum SemguardHttp {\n    static func handle() -> Int {\n        SemguardCore.settings().count\n    }\n}\n",
  },
  python: {
    retry: "from . import semguard_http\n\n\ndef retry() -> int:\n    return semguard_http.handle()\n",
    handle: "def handle() -> int:\n    return 64\n",
    settings: 'import os\n\n\ndef settings() -> str:\n    return os.environ.get("APP_MODE", "")\n',
    handleSettings: "from . import semguard_core\n\n\ndef handle() -> int:\n    return len(semguard_core.settings())\n",
  },
};

/** The layers' files, declared as modules where the language needs it. */
function layerFiles(language: Language, p: Place, core: string, http: string): Record<string, Change> {
  const l = layersOf(language, p);
  const files: Record<string, Change> = { [l.core]: write(core), [l.http]: write(http) };
  if (language === "rust") files[p.crateRoot!] = append("mod semguard_core;\nmod semguard_http;");
  return files;
}

const PREFIX: Record<Language, string> = { rust: "rust", typescript: "ts", swift: "swift", python: "py" };
const PACK: Record<Language, string> = { rust: "rust", typescript: "typescript", swift: "swift", python: "python" };

/** The defects every language has: comments, layers and what handlers reach. */
function everyLanguage(language: Language, comment: string, probe: string): Defect[] {
  const code = LAYER_CODE[language];
  const id = PREFIX[language];
  const pack = PACK[language];
  const layerRules: Partial<Record<ToolName, string>> = {
    rust: {},
    typescript: { eslint: "import-x/no-restricted-paths", oxlint: "eslint(no-restricted-imports)", biome: "lint/style/noRestrictedImports" },
    swift: { swiftlint: "semguard_layers" },
    python: { ruff: "TID251" },
  }[language];
  const commentedOut = {
    rust: ["let capacity = buffer.len() * 2;", "buffer.resize(capacity, 0);"],
    typescript: ["const capacity = buffer.length * 2;", "buffer.fill(0, capacity);"],
    swift: ["let capacity = buffer.count * 2", "buffer.reserveCapacity(capacity)"],
    python: ["capacity = len(buffer) * 2", "buffer.extend([0] * capacity)"],
  }[language];
  const defects: Defect[] = [
    appended(`${id}-narration`, language, "narration", "a comment that narrates a change", `${comment} Changed this to use the line buffer instead of the old one.\n${probe}`, {
      semguard: `${pack}/comment-change-narration`,
    }),
    {
      id: `${id}-layer`,
      language,
      category: "layer",
      label: "the core calls into the handlers",
      changes: (p) => layerFiles(language, p, code.retry, code.handle),
      reportedIn: (p) => [layersOf(language, p).core],
      rules: { semguard: "layers", ...layerRules },
    },
    {
      id: `${id}-reach`,
      language,
      category: "reach",
      label: "a handler reads the environment, through the core",
      changes: (p) => layerFiles(language, p, code.settings, code.handleSettings),
      reportedIn: (p) => [layersOf(language, p).http],
      rules: { semguard: "handlers-are-given-config" },
    },
  ];
  // Rust's commented-out code is the defect it had first, with its own id.
  if (language !== "rust") {
    defects.push(
      appended(`${id}-commented-out`, language, "commented-out", "commented-out code", commentedOut.map((l) => `${comment} ${l}`).join("\n") + `\n${probe}`, {
        semguard: `${pack}/comment-commented-out-code`,
        ...(language === "python" ? { ruff: "ERA001" } : {}),
      }),
    );
  }
  return defects;
}

const DEFECTS: Defect[] = [
  appended("rust-dbg", "rust", "pattern", "`dbg!` left in", "pub fn semguard_probe(n: usize) -> usize {\n    dbg!(n)\n}", {
    semguard: "rust/no-dbg",
    clippy: "clippy::dbg_macro",
  }),
  appended("rust-unwrap", "rust", "pattern", "`unwrap()` in a library", "pub fn semguard_probe(s: &str) -> u32 {\n    s.parse().unwrap()\n}", {
    semguard: "rust/no-unwrap",
    clippy: "clippy::unwrap_used",
  }),
  {
    id: "rust-cycle",
    language: "rust",
    category: "cycle",
    label: "two modules that depend on each other",
    changes: (p) => ({
      [p.crateRoot!]: append("mod semguard_a;\nmod semguard_b;"),
      [`${p.dir}/semguard_a.rs`]: write("pub(crate) fn a() {\n    crate::semguard_b::b();\n}\n"),
      [`${p.dir}/semguard_b.rs`]: write("pub(crate) fn b() {\n    crate::semguard_a::a();\n}\n"),
    }),
    reportedIn: (p) => [`${p.dir}/semguard_a.rs`, `${p.dir}/semguard_b.rs`],
    rules: { semguard: "structure/no-module-cycles" },
  },
  appended(
    "rust-commented-out",
    "rust",
    "commented-out",
    "commented-out code",
    "// let capacity = buffer.len() * 2;\n// buffer.resize(capacity, 0);\npub fn semguard_probe() {}",
    { semguard: "rust/comment-commented-out-code" },
  ),
  appended(
    "ts-console",
    "typescript",
    "pattern",
    "`console.log` left in",
    'export function semguardProbe(n: number): number {\n  console.log("n", n);\n  return n;\n}',
    { semguard: "typescript/no-console", eslint: "no-console", oxlint: "eslint(no-console)", biome: "lint/suspicious/noConsole" },
  ),
  appended(
    "ts-non-null",
    "typescript",
    "pattern",
    "a non-null assertion (`x!`)",
    'export function semguardProbe(m: Map<string, number>): number {\n  return m.get("a")!;\n}',
    {
      semguard: "typescript/no-non-null-assertion",
      eslint: "@typescript-eslint/no-non-null-assertion",
      oxlint: "typescript(no-non-null-assertion)",
      biome: "lint/style/noNonNullAssertion",
    },
  ),
  appended(
    "ts-empty-catch",
    "typescript",
    "pattern",
    "an empty `catch`",
    "export function semguardProbe(f: () => void): void {\n  try {\n    f();\n  } catch {}\n}",
    { semguard: "typescript/no-empty-catch", eslint: "no-empty", oxlint: "eslint(no-empty)", biome: "lint/suspicious/noEmptyBlockStatements" },
  ),
  {
    id: "ts-cycle",
    language: "typescript",
    category: "cycle",
    label: "two files that import each other",
    changes: (p) => ({
      [`${p.dir}/semguard-a.ts`]: write('import { b } from "./semguard-b.js";\nexport function a(): number {\n  return b() + 1;\n}\n'),
      [`${p.dir}/semguard-b.ts`]: write('import { a } from "./semguard-a.js";\nexport function b(): number {\n  return a() - 1;\n}\n'),
    }),
    reportedIn: (p) => [`${p.dir}/semguard-a.ts`, `${p.dir}/semguard-b.ts`],
    rules: { semguard: "structure/no-module-cycles", eslint: "import-x/no-cycle", oxlint: "import(no-cycle)", biome: "lint/suspicious/noImportCycles" },
  },
  appended("swift-force-unwrap", "swift", "pattern", "a force unwrap (`x!`)", 'func semguardProbe(_ values: [String: Int]) -> Int {\n    values["a"]!\n}', {
    semguard: "swift/no-force-unwrap",
    swiftlint: "force_unwrapping",
  }),
  appended(
    "swift-force-try",
    "swift",
    "pattern",
    "`try!`",
    "func semguardProbe(_ data: [UInt8]) -> Int {\n    try! semguardDecode(data)\n}\nfunc semguardDecode(_ data: [UInt8]) throws -> Int { data.count }",
    { semguard: "swift/no-force-try", swiftlint: "force_try" },
  ),
  appended("swift-print", "swift", "pattern", "`print` left in a library", 'func semguardProbe(_ value: Int) {\n    print("value", value)\n}', {
    semguard: "swift/no-print",
  }),
  appended("py-print", "python", "pattern", "`print` left in a library", 'def semguard_probe(n: int) -> int:\n    print("n", n)\n    return n', {
    semguard: "python/no-print",
    ruff: "T201",
  }),
  appended("py-bare-except", "python", "pattern", "a bare `except:`", "def semguard_probe(f):\n    try:\n        return f()\n    except:\n        return None", {
    semguard: "python/no-bare-except",
    ruff: "E722",
  }),
  appended("py-mutable-default", "python", "pattern", "a mutable default argument", "def semguard_probe(items=[]):\n    items.append(1)\n    return items", {
    semguard: "python/no-mutable-defaults",
    ruff: "B006",
  }),
  appended("py-placeholder", "python", "placeholder", "a function stubbed with `pass`", "def semguard_probe(order):\n    pass", {
    semguard: "python/no-placeholder-bodies",
  }),
  {
    id: "py-cycle",
    language: "python",
    category: "cycle",
    label: "two modules that import each other",
    changes: (p) => ({
      [`${p.dir}/semguard_a.py`]: write("from . import semguard_b\n\n\ndef a() -> int:\n    return semguard_b.b() + 1\n"),
      [`${p.dir}/semguard_b.py`]: write("from . import semguard_a\n\n\ndef b() -> int:\n    return semguard_a.a() - 1\n"),
    }),
    reportedIn: (p) => [`${p.dir}/semguard_a.py`, `${p.dir}/semguard_b.py`],
    rules: { semguard: "structure/no-module-cycles" },
  },
  ...everyLanguage("rust", "//", "pub fn semguard_probe() -> usize {\n    0\n}"),
  ...everyLanguage("typescript", "//", "export function semguardProbe(): number {\n  return 0;\n}"),
  ...everyLanguage("swift", "//", "func semguardProbe() -> Int {\n    0\n}"),
  ...everyLanguage("python", "#", "\n\ndef semguard_probe() -> int:\n    return 0"),
];

type ToolName = "semguard" | "clippy" | "eslint" | "oxlint" | "biome" | "swiftlint" | "ruff";

/** What a tool said about the tree: each finding's rule and file, relative to the root. */
interface Finding {
  rule: string;
  file: string;
}

interface Tool {
  name: ToolName;
  languages: Language[];
  /** Its version, as it says it. */
  version(root: string): string;
  /** Gets the tree ready to be checked by it: config files, state kept between runs. */
  prepare(root: string, state: string, cold: boolean, target: Target): void;
  /** The command, and its environment, that checks the whole project. */
  command(root: string, state: string, target: Target): { argv: string[]; env: Record<string, string> };
  findings(stdout: string, root: string): Finding[];
}

function relative(root: string, file: string): string {
  const path = file.startsWith("file://") ? new URL(file).pathname : file;
  return path.startsWith(root + "/") ? path.slice(root.length + 1) : path.replace(/^\.\//, "");
}

function versionOf(argv: string[], cwd: string): string {
  const out = spawnSync(argv[0]!, argv.slice(1), { cwd, encoding: "utf8" });
  return `${out.stdout}${out.stderr}`.trim().split("\n")[0] ?? "";
}

let semguardBinary = join(REPO, "target", "release", "semguard");

const TOOLS: Tool[] = [
  {
    name: "semguard",
    languages: ["rust", "typescript", "swift", "python"],
    version: (root) => versionOf([semguardBinary, "--version"], root),
    prepare(root, state, cold) {
      // The warm state is the agent's: a server that has checked the tree before.
      if (cold) return;
      spawnSync(semguardBinary, ["--root", root, "check", "--format", "json"], { env: semguardEnv(state, true), encoding: "utf8" });
    },
    command: (root, state) => ({
      argv: [semguardBinary, "--root", root, "check", "--format", "json"],
      env: semguardEnv(state, !coldScenario),
    }),
    findings: (stdout) =>
      (JSON.parse(stdout).violations as { rule: string; file: string | null; status: string }[])
        .filter((v) => v.status === "new" && v.file !== null)
        .map((v) => ({ rule: v.rule, file: v.file! })),
  },
  {
    name: "clippy",
    languages: ["rust"],
    version: (root) => versionOf(["cargo", "clippy", "--version"], root),
    prepare(root, state, cold) {
      if (!cold) spawnSync("cargo", clippyArgs(), { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(state, "target") }, encoding: "utf8" });
    },
    command: (_root, state) => ({ argv: ["cargo", ...clippyArgs()], env: { CARGO_TARGET_DIR: join(state, "target") } }),
    findings(stdout, root) {
      const found: Finding[] = [];
      for (const line of stdout.split("\n")) {
        if (!line.startsWith("{")) continue;
        const message = JSON.parse(line);
        const code = message.message?.code?.code;
        if (message.reason !== "compiler-message" || typeof code !== "string") continue;
        for (const span of message.message.spans ?? []) found.push({ rule: code, file: relative(root, span.file_name) });
      }
      return found;
    },
  },
  {
    name: "eslint",
    languages: ["typescript"],
    version: (root) => `eslint ${versionOf([join(BIN, "eslint"), "--version"], root)}`,
    prepare(root, state, cold) {
      if (!cold) spawnSync(join(BIN, "eslint"), eslintArgs(state), { cwd: root, encoding: "utf8", maxBuffer: 1 << 30 });
    },
    command: (_root, state) => ({ argv: [join(BIN, "eslint"), ...eslintArgs(state)], env: {} }),
    findings: (stdout, root) =>
      (JSON.parse(stdout) as { filePath: string; messages: { ruleId: string | null }[] }[]).flatMap((file) =>
        file.messages.filter((m) => m.ruleId !== null).map((m) => ({ rule: m.ruleId!, file: relative(root, file.filePath) })),
      ),
  },
  {
    name: "oxlint",
    languages: ["typescript"],
    version: (root) => `oxlint ${versionOf([join(BIN, "oxlint"), "--version"], root).replace(/^Version:\s*/, "")}`,
    prepare() {},
    command: () => ({ argv: [join(BIN, "oxlint"), "-c", join(TOOLS_DIR, "oxlintrc.json"), "--format", "json", "."], env: {} }),
    findings: (stdout, root) =>
      (JSON.parse(stdout).diagnostics as { code: string; filename: string }[]).map((d) => ({ rule: d.code, file: relative(root, d.filename) })),
  },
  {
    name: "biome",
    languages: ["typescript"],
    version: (root) => `biome ${versionOf([join(BIN, "biome"), "--version"], root).replace(/^Version:\s*/, "")}`,
    prepare() {},
    // Biome reads the project's files only with its configuration's path relative to it.
    command: (root) => ({
      argv: [join(BIN, "biome"), "lint", "--config-path", relativePath(root, TOOLS_DIR), "--reporter", "json", "--max-diagnostics", "none", "."],
      env: {},
    }),
    findings: (stdout, root) =>
      (JSON.parse(stdout).diagnostics as { category: string; location: { path: string | { file: string } } }[]).map((d) => ({
        rule: d.category,
        file: relative(root, typeof d.location.path === "string" ? d.location.path : d.location.path.file),
      })),
  },
  {
    name: "swiftlint",
    languages: ["swift"],
    version: (root) => `swiftlint ${versionOf(["swiftlint", "version"], root)}`,
    prepare(root, state, cold) {
      if (!cold) spawnSync("swiftlint", swiftlintArgs(state), { cwd: root, encoding: "utf8", maxBuffer: 1 << 30 });
    },
    command: (_root, state) => ({ argv: ["swiftlint", ...swiftlintArgs(state)], env: {} }),
    findings: (stdout, root) =>
      (JSON.parse(stdout) as { rule_id: string; file: string }[]).map((v) => ({ rule: v.rule_id, file: relative(root, v.file) })),
  },
  {
    name: "ruff",
    languages: ["python"],
    version: (root) => versionOf([ruffBinary(), "--version"], root),
    prepare(root, state, cold, target) {
      if (!cold) spawnSync(ruffBinary(), ruffArgs(state, target), { cwd: root, encoding: "utf8", maxBuffer: 1 << 30 });
    },
    command: (_root, state, target) => ({ argv: [ruffBinary(), ...ruffArgs(state, target)], env: {} }),
    findings: (stdout, root) =>
      (JSON.parse(stdout) as { code: string | null; filename: string }[])
        .filter((d) => d.code !== null)
        .map((d) => ({ rule: d.code!, file: relative(root, d.filename) })),
  },
];

/** Ruff: `RUFF`, or the one on the path. */
function ruffBinary(): string {
  return process.env.RUFF ?? "ruff";
}

/**
 * Ruff with only the defects' rules. The layer is a ban on importing the handlers
 * (`banned-api`), which is the whole project's, so it's ignored everywhere but the core.
 */
function ruffArgs(state: string, target: Target): string[] {
  const http = `${target.place.package}.semguard_http`;
  return [
    "check",
    "--isolated",
    "--select",
    "T201,E722,B006,ERA001,TID251",
    "--config",
    `lint.flake8-tidy-imports.banned-api.'${http}'.msg = "The core doesn't depend on the handlers."`,
    "--config",
    `lint.per-file-ignores = { "!**/semguard_core.py" = ["TID251"] }`,
    "--output-format",
    "json",
    "--exit-zero",
    "--cache-dir",
    join(state, "ruff-cache"),
    ".",
  ];
}

let coldScenario = false;

function semguardEnv(state: string, server: boolean): Record<string, string> {
  const env: Record<string, string> = { ...(process.env as Record<string, string>), SEMGUARD_HOME: join(state, "semguard-home"), SEMGUARD_SERVER: server ? "on" : "off" };
  delete env.CI;
  return env;
}

/** Clippy with the lints for the defects on: `dbg_macro` and `unwrap_used` are off by default. */
function clippyArgs(): string[] {
  return ["clippy", "--workspace", "--message-format", "json", "--", "-W", "clippy::dbg_macro", "-W", "clippy::unwrap_used"];
}

/** ESLint at its fastest: with its cache, which a cold run starts without. */
function eslintArgs(state: string): string[] {
  return ["-c", join(TOOLS_DIR, "eslint.config.mjs"), "--format", "json", "--cache", "--cache-location", join(state, "eslintcache"), "."];
}

function swiftlintArgs(state: string): string[] {
  return ["lint", "--config", join(TOOLS_DIR, "swiftlint.yml"), "--reporter", "json", "--quiet", "--cache-path", join(state, "swiftlint-cache")];
}

// ---------------------------------------------------------------------------------------

interface Run {
  wallMs: number;
  exit: number;
  found: boolean;
  /** How many findings it reported in all, of any rule. */
  findings: number;
}

interface Point {
  target: string;
  defect: string;
  tool: ToolName;
  scenario: "warm" | "cold";
  /** The tool's rule for the defect, or null if it has none. */
  rule: string | null;
  loadAvg: number[];
  runs: Run[];
}

interface Results {
  schemaVersion: number;
  generatedAt: string;
  label: string;
  commit: string;
  dirty: boolean;
  machine: { platform: string; arch: string; cpu: string; cpus: number; memoryBytes: number };
  tools: Record<string, string>;
  targets: { name: string; language: Language; url: string; rev: string; place: Place }[];
  config: { runs: number; scenarios: string[] };
  notes: string;
  defects: { id: string; language: Language; category: Category; label: string }[];
  points: Point[];
}

function git(args: string[], cwd: string): string {
  return execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
}

/** The target's clone at its revision, with the harness's semguard.toml. */
function checkout(target: Target): string {
  const dir = join(BENCH, ".targets", "defects", target.name);
  if (!existsSync(join(dir, ".git"))) {
    mkdirSync(dir, { recursive: true });
    git(["init", "-q"], dir);
    // A local clone (`DEFECTS_MIRRORS`, `:`-separated directories of clones) saves the fetch.
    const mirror = (process.env.DEFECTS_MIRRORS ?? "")
      .split(":")
      .filter((d) => d !== "")
      .map((d) => join(d, target.name))
      .find((d) => existsSync(join(d, ".git")));
    git(["fetch", "-q", "--depth", "1", mirror ? `file://${mirror}` : target.url, target.rev], dir);
    git(["checkout", "-q", "FETCH_HEAD"], dir);
  }
  if (git(["rev-parse", "HEAD"], dir) !== target.rev) throw new Error(`${dir} is not at ${target.rev}`);
  reset(dir, target);
  if (target.install) {
    const installed = spawnSync(target.install[0]!, target.install.slice(1), { cwd: dir, encoding: "utf8", maxBuffer: 1 << 30 });
    if (installed.error) {
      throw new Error(`${target.name}: \`${target.install.join(" ")}\` didn't start: ${installed.error.message}`);
    }
    if (installed.status !== 0) {
      const stderr = (installed.stderr ?? "").slice(-2000);
      throw new Error(`${target.name}: \`${target.install.join(" ")}\` exited ${installed.status}:\n${stderr}`);
    }
    reset(dir, target);
  }
  return dir;
}

/** The tree as it is at its revision, plus the harness's semguard.toml. */
function reset(dir: string, target: Target) {
  git(["checkout", "-q", "--", "."], dir);
  git(["clean", "-qfd", "--exclude=node_modules", "--exclude=semguard.toml", "--exclude=.semguard"], dir);
  rmSync(join(dir, ".semguard"), { recursive: true, force: true });
  // Each tool is configured by the harness alone, and Biome would also read a project's
  // own configurations, nested ones too: n8n's 28 are Biome 1's, which Biome 2 refuses.
  for (const file of git(["ls-files", "--", "biome.json", "biome.jsonc", "**/biome.json", "**/biome.jsonc"], dir).split("\n")) {
    if (file !== "") rmSync(join(dir, file), { force: true });
  }
  writeFileSync(join(dir, "semguard.toml"), target.semguardToml);
  mkdirSync(join(dir, ".semguard", "rules"), { recursive: true });
  for (const [name, rule] of Object.entries(projectRules(target))) writeFileSync(join(dir, ".semguard", "rules", name), rule);
}

function apply(dir: string, target: Target, defect: Defect) {
  for (const [file, change] of Object.entries(defect.changes(target.place))) {
    const path = join(dir, file);
    const old = existsSync(path) ? readFileSync(path, "utf8") : null;
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, change(old));
  }
}

function measureOnce(tool: Tool, root: string, state: string, target: Target, defect: Defect): Run {
  const { argv, env } = tool.command(root, state, target);
  const started = process.hrtime.bigint();
  const child = spawnSync(argv[0]!, argv.slice(1), { cwd: root, env: { ...process.env, ...env }, encoding: "utf8", maxBuffer: 1 << 30 });
  const wallMs = Number(process.hrtime.bigint() - started) / 1e6;
  const exit = child.status ?? -1;
  let findings: Finding[];
  try {
    findings = tool.findings(child.stdout, root);
  } catch (err) {
    throw new Error(`${tool.name} exited ${exit}, and its output isn't what it reports: ${err}\n${child.stderr.slice(0, 2000)}\n${child.stdout.slice(0, 2000)}`);
  }
  const rule = defect.rules[tool.name];
  const found = rule !== undefined && findings.some((f) => f.rule === rule && defect.reportedIn(target.place).includes(f.file));
  return { wallMs, exit, found, findings: findings.length };
}

function stopServer(state: string) {
  spawnSync(semguardBinary, ["server", "stop"], { env: semguardEnv(state, true) });
}

function save(path: string, results: Results) {
  writeFileSync(`${path}.tmp`, JSON.stringify(results, null, 2));
  renameSync(`${path}.tmp`, path);
}

function main() {
  const { values } = parseArgs({
    options: {
      semguard: { type: "string" },
      target: { type: "string", multiple: true },
      tool: { type: "string", multiple: true },
      defect: { type: "string", multiple: true },
      scenario: { type: "string", multiple: true },
      runs: { type: "string", default: "7" },
      label: { type: "string", default: "run" },
    },
  });
  if (values.semguard) semguardBinary = resolve(values.semguard);
  const runs = Number(values.runs);
  const scenarios = (values.scenario ?? ["warm", "cold"]) as ("warm" | "cold")[];
  const targets = TARGETS.filter((t) => !values.target || values.target.includes(t.name));
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  const path = join(BENCH, "results", `${stamp}-defects-${values.label}.json`);
  mkdirSync(dirname(path), { recursive: true });
  const cpu = cpus()[0]?.model ?? "unknown";
  const results: Results = {
    schemaVersion: SCHEMA_VERSION,
    generatedAt: new Date().toISOString(),
    label: values.label!,
    commit: git(["rev-parse", "HEAD"], REPO),
    // What the harness writes (results, targets) is untracked: only a tracked change is.
    dirty: git(["status", "--porcelain", "--untracked-files=no"], REPO) !== "",
    machine: { platform: platform(), arch: arch(), cpu, cpus: cpus().length, memoryBytes: totalmem() },
    tools: {},
    targets: targets.map(({ name, language, url, rev, place }) => ({ name, language, url, rev, place })),
    config: { runs, scenarios },
    defects: DEFECTS.map(({ id, language, category, label }) => ({ id, language, category, label })),
    notes:
      "Wall time of the tool's process, from the harness (process.hrtime), checking the whole project after one edit. " +
      "warm: the tool ran on the tree before the edit, keeping what it keeps (semguard: its server; clippy: its target dir; " +
      "ESLint and SwiftLint: their caches; oxlint and Biome keep nothing). cold: nothing kept. A defect is found when the " +
      "tool reports its rule for it on the edited file. Tools take turns, rotated each run.",
    points: [],
  };
  for (const target of targets) {
    const root = checkout(target);
    const tools = TOOLS.filter((t) => t.languages.includes(target.language) && (!values.tool || values.tool.includes(t.name)));
    for (const tool of tools) results.tools[tool.name] = tool.version(root);
    const chosen = DEFECTS.filter((d) => d.language === target.language && (!values.defect || values.defect.includes(d.id)));
    for (const scenario of scenarios) {
      coldScenario = scenario === "cold";
      const defects = coldScenario ? chosen.filter((d) => d.category === "pattern") : chosen;
      // Warm, each tool keeps its state from run to run and defect to defect, as it would
      // between an agent's edits; cold, it starts from nothing each time.
      const warmState = new Map(tools.map((tool) => [tool.name, mkdtempSync(join(tmpdir(), `defects-${tool.name}-`))]));
      for (const defect of defects) {
        const points = new Map(tools.map((tool) => [tool.name, [] as Run[]]));
        const count = scenario === "cold" ? Math.min(runs, 3) : runs;
        for (let run = 0; run < count; run++) {
          const order = tools.map((_, i) => tools[(i + run) % tools.length]!);
          for (const tool of order) {
            const state = scenario === "cold" ? mkdtempSync(join(tmpdir(), `defects-${tool.name}-`)) : warmState.get(tool.name)!;
            reset(root, target);
            tool.prepare(root, state, scenario === "cold", target);
            apply(root, target, defect);
            const measured = measureOnce(tool, root, state, target, defect);
            points.get(tool.name)!.push(measured);
            reset(root, target);
            if (scenario === "cold") {
              if (tool.name === "semguard") stopServer(state);
              rmSync(state, { recursive: true, force: true });
            }
            console.log(
              `${target.name} ${scenario} ${defect.id} ${tool.name.padEnd(9)} run ${run + 1}/${count}: ` +
                `${measured.wallMs.toFixed(0).padStart(7)} ms ${measured.found ? "found" : defect.rules[tool.name] ? "MISSED" : "no rule"}`,
            );
          }
        }
        for (const tool of tools) {
          results.points.push({
            target: target.name,
            defect: defect.id,
            tool: tool.name,
            scenario,
            rule: defect.rules[tool.name] ?? null,
            loadAvg: loadavg(),
            runs: points.get(tool.name)!,
          });
        }
        save(path, results);
      }
      for (const [name, state] of warmState) {
        if (name === "semguard") stopServer(state);
        rmSync(state, { recursive: true, force: true });
      }
    }
  }
  console.log(`wrote ${path}`);
}

export { DEFECTS, TARGETS, type Category, type Results };
if (process.argv[1] === new URL(import.meta.url).pathname) main();
