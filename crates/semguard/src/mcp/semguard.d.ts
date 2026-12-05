/** What semguard answers about the project the script runs in. Each call returns at once (no promise); `await` on one is harmless. A call that fails throws an Error saying why. */
declare const semguard: {
  /** Checks the project now, as `semguard check` does, through semguard server: what `semguard check --format json` prints. */
  check(): Report;
  /** The project's rules: its own (`.semguard/rules/*.dl`) and those of the packs it has on. */
  rules(): Rule[];
  /** One rule, with its source: `no-unwrap`, or a pack's `rust/no-unwrap`. */
  rule(name: string): Rule & { source: string };
  /** Every rule pack semguard ships. A project turns one on with `[rules] packs = ["rust"]` in semguard.toml. */
  packs(): Pack[];
  /** Every relation a rule can read, with what a fact of it says. */
  relations(): Relation[];
  /** How a rule is written, as Markdown: terms, negation, comparisons, strings, aggregates, the library, scope, bases, severity, packs. */
  language(): string;
  /** Runs a query, or a whole draft rule (its facts and rules, then its queries), over the project's facts, without writing it: each binding of its variables. */
  query(source: string): Answer[];
  /** A file's facts as rules see them, extracted now: its symbols and syntax. Only `relations`, if given. */
  facts(file: string, relations?: string[]): Fact[];
  /** What semguard server runs, or null if none does. */
  server(): Server | null;
};

/** Adds a value to the script's output: a string as is, anything else as JSON. A `return`ed value is added too. */
declare function text(value: unknown): void;
/** `log`, `info`, `warn`, `error` and `debug` add their values to the output, joined by spaces. */
declare const console: Record<"log" | "info" | "warn" | "error" | "debug", (...values: unknown[]) => void>;

type Severity = "error" | "warning" | "off";
type Value = string | number;
/** A variable of a query, and what it was bound to: `{ From: "app::f", Line: 3 }`. */
type Answer = Record<string, Value>;

interface Violation {
  rule: string;
  severity: "error" | "warning";
  /** What the rule asks. */
  summary: string;
  file: string | null;
  line: number | null;
  /** The parser's range, when known. One-based lines and UTF-16 columns; end exclusive. */
  span?: { start: { line: number; column: number }; end: { line: number; column: number }; snippet: string };
  /** File rules expose syntax IDs in raw bindings; use span or file:line to locate the edit. */
  file_scoped?: boolean;
  /** What the rule's variables were bound to. */
  bindings: Answer;
  /** `new` fails a check; the others are a base's (`--base`) or the baseline's. */
  status: "new" | "baselined";
}

interface Report {
  /** Whether it has no new error. */
  passed: boolean;
  violations: Violation[];
  counts: { errors: number; warnings: number; baselined: number };
  /** The rules checked, with why each exists (`help`). */
  rules: { name: string; severity: Severity; summary: string; help: string; path: string }[];
  files: { total: number; by_stat: number; by_content: number; computed: number };
  symbols: number;
  facts: number;
  timings_ms: Record<string, number>;
}

interface Rule {
  name: string;
  severity: Severity;
  /** What it asks: its comment's first paragraph. */
  summary: string;
  /** Why: the rest of its comment. */
  help: string;
  /** Its file: the project's, or `<semguard>/packs/<pack>/rules/<rule>.dl`. */
  path: string;
  /** `project` if it's checked over the project, else the language whose files it's checked one at a time. */
  /** `project`, or the language whose files it's checked in one at a time: `rust`, `go`. */
  scope: "project" | "rust" | "typescript" | "swift" | "csharp" | "python" | (string & {});
  /** The relations of semguard's it reads. */
  reads: string[];
}

interface Pack {
  name: string;
  /** Whether the project has it on. */
  on: boolean;
  summary: string;
  languages: string[];
  /** The skills, guides and agent rules its rules state. */
  sources: string[];
  /** Its rules, and what each does unless semguard.toml says otherwise. */
  rules: { name: string; severity: Severity }[];
}

interface Relation {
  /** `ref`, `rust:node`. Core relations have no prefix. */
  name: string;
  /** Its arguments' names: `["From", "To", "Kind", "File", "Line"]`. */
  args: string[];
  doc: string;
  /** The language whose files it's syntax of, read one file at a time; null if it's the project's. A rule can't read both. */
  syntax: "rust" | "typescript" | "swift" | "csharp" | "python" | (string & {}) | null;
  /** The kinds a `*:syntax` relation's `Kind` takes. */
  kinds: string[];
}

interface Fact {
  relation: string;
  args: Value[];
}

interface Server {
  version: string;
  pid: number;
  up_s: number;
  projects: { root: string; inputs: number | null; checked_ago_s: number | null; checks: number; reused: number; watching: boolean }[];
}
