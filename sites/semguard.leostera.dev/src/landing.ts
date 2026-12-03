/**
 * The semguard landing page: warm paper, the shield mark, headline speedups, 1-click agent
 * onboarding + install, semguard in an agent's turn, benchmark tables, and one line of CI.
 */
import { BENCHMARK } from './benchmark.ts';
import { WAVE_BENCHMARKS, WAVE_BENCH_BY_ID } from './wave-benchmark.ts';
import { esc } from './html.ts';
import { languageList, RULES } from './languages.ts';
import { onboardPrompt } from './onboarding.ts';
import { capabilityTable, provenance, speedBars, speedTable, speedupList, waveSpeedBars } from './results.ts';
import { paint, SESSIONS } from './sessions.ts';

/** The one line of CI: checks the project as the pull request leaves it. */
const ACTION = `- uses: leostera/semguard@v0`;

/** Any agent that runs commands can be onboarded; plugins ship for all four. */
const AGENTS = ['pi', 'claude', 'codex', 'opencode'];

/** Real coding-agent sessions with semguard wired in: once installed, it runs automatically. */
export const AGENT_SHOTS: { agent: string; name: string; file: string; caption: string }[] = [
  {
    agent: 'codex',
    name: 'Codex',
    file: 'codex',
    caption: 'Codex gets bounced by the Stop hook on an as cast and empty catch, and fixes both cleanly.',
  },
  {
    agent: 'claude',
    name: 'Claude Code',
    file: 'claude',
    caption: 'Claude Code checks handlers-no-env automatically and keeps process.env out of handlers.',
  },
  {
    agent: 'pi',
    name: 'Pi',
    file: 'pi',
    caption: 'Pi catches a module cycle between metrics and orders and extracts Order to break it.',
  },
  {
    agent: 'opencode',
    name: 'OpenCode',
    file: 'opencode',
    caption: 'OpenCode runs semguard before finishing and flags a change-narration comment.',
  },
];

/** Supported languages with their logo icons, pack rule counts, and companion linters. */
interface LangCardMeta {
  id: string;
  name: string;
  rules: number;
  linter: string;
  bench?: { tool: string; toolMs: number; sgMs: number };
}

const LANG_CARDS: LangCardMeta[] = [
  { id: 'rust', name: 'Rust', rules: 51, linter: 'clippy', bench: { tool: 'clippy', toolMs: 4385, sgMs: 250 } },
  { id: 'typescript', name: 'TypeScript', rules: 43, linter: 'Biome / ESLint', bench: { tool: 'Biome', toolMs: 1447, sgMs: 77 } },
  { id: 'swift', name: 'Swift', rules: 44, linter: 'SwiftLint', bench: { tool: 'SwiftLint', toolMs: 189, sgMs: 53 } },
  { id: 'python', name: 'Python', rules: 46, linter: 'Ruff', bench: { tool: 'Ruff', toolMs: 16.1, sgMs: 16.3 } },
  { id: 'csharp', name: 'C#', rules: 49, linter: 'Roslyn' },
  { id: 'go', name: 'Go', rules: 46, linter: 'golangci-lint' },
  { id: 'java', name: 'Java', rules: 43, linter: 'Checkstyle' },
  { id: 'c', name: 'C', rules: 37, linter: 'Cppcheck / clang-tidy' },
  { id: 'cpp', name: 'C++', rules: 37, linter: 'Cppcheck / clang-tidy' },
  { id: 'php', name: 'PHP', rules: 39, linter: 'PHPStan' },
  { id: 'ruby', name: 'Ruby', rules: 37, linter: 'RuboCop' },
  { id: 'kotlin', name: 'Kotlin', rules: 34, linter: 'detekt' },
  { id: 'bash', name: 'Bash', rules: 33, linter: 'ShellCheck' },
  { id: 'zsh', name: 'Zsh', rules: 28, linter: 'ShellCheck' },
  { id: 'elixir', name: 'Elixir', rules: 28, linter: 'Credo' },
  { id: 'erlang', name: 'Erlang', rules: 25, linter: 'Elvis' },
  { id: 'ocaml', name: 'OCaml', rules: 25, linter: 'ocamlformat' },
  { id: 'haskell', name: 'Haskell', rules: 26, linter: 'HLint' },
  { id: 'lean', name: 'Lean', rules: 23, linter: 'lake' },
  { id: 'zig', name: 'Zig', rules: 28, linter: 'zlint' },
  { id: 'gdscript', name: 'GDScript', rules: 23, linter: 'gdlint' },
  { id: 'verse', name: 'Verse', rules: 22, linter: 'UEFN' },
  { id: 'lua', name: 'Lua', rules: 27, linter: 'Selene' },
  { id: 'proto', name: 'Protobuf', rules: 22, linter: 'buf lint' },
  { id: 'gleam', name: 'Gleam', rules: 22, linter: 'gleam check' },
  { id: 'julia', name: 'Julia', rules: 22, linter: 'JET.jl' },
  { id: 'nix', name: 'Nix', rules: 27, linter: 'statix' },
  { id: 'odin', name: 'Odin', rules: 23, linter: 'odin check' },
  { id: 'datalog', name: 'Datalog', rules: 17, linter: 'datafox' },
  { id: 'prolog', name: 'Prolog', rules: 19, linter: 'swipl' },
  { id: 'rescript', name: 'ReScript', rules: 22, linter: 'reanalyze' },
  { id: 'sql', name: 'SQL', rules: 26, linter: 'SQLFluff' },
  { id: 'spock', name: 'Spock', rules: 17, linter: 'spock' },
  { id: 'toml', name: 'TOML', rules: 19, linter: 'taplo' },
  { id: 'yaml', name: 'YAML', rules: 24, linter: 'yamllint' },
  { id: 'json', name: 'JSON', rules: 8, linter: 'jsonlint' },
  { id: 'asm', name: 'Assembly', rules: 17, linter: 'as / nasm' },
  { id: 'carbon', name: 'Carbon', rules: 19, linter: 'carbon' },
  { id: 'clojure', name: 'Clojure', rules: 22, linter: 'clj-kondo' },
  { id: 'crystal', name: 'Crystal', rules: 19, linter: 'Ameba' },
  { id: 'd', name: 'D', rules: 25, linter: 'D-Scanner' },
  { id: 'dart', name: 'Dart', rules: 27, linter: 'dart analyze' },
  { id: 'fsharp', name: 'F#', rules: 21, linter: 'FSharpLint' },
  { id: 'fortran', name: 'Fortran', rules: 23, linter: 'Fortitude' },
  { id: 'make', name: 'Makefile', rules: 20, linter: 'checkmake' },
  { id: 'mojo', name: 'Mojo', rules: 20, linter: 'mojo' },
  { id: 'objc', name: 'Objective-C', rules: 27, linter: 'OCLint' },
  { id: 'perl', name: 'Perl', rules: 25, linter: 'Perl::Critic' },
  { id: 'pony', name: 'Pony', rules: 16, linter: 'ponyc' },
  { id: 'wasm', name: 'WebAssembly', rules: 17, linter: 'wasm-tools' },
];

function fmtShortMs(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)}ms`;
  return `${(ms / 1000).toFixed(2)}s`;
}

function renderLangCard(lang: LangCardMeta): string {
  const wave = WAVE_BENCH_BY_ID[lang.id];
  const bench = lang.bench ?? (wave ? { tool: wave.tool, toolMs: wave.toolMs, sgMs: wave.sgMs } : undefined);
  if (bench) {
    const { tool, toolMs, sgMs } = bench;
    const maxMs = Math.max(toolMs, sgMs);
    const toolPct = Math.max(4, Math.round((toolMs / maxMs) * 100));
    const sgPct = Math.max(4, Math.round((sgMs / maxMs) * 100));
    const ratio = toolMs / sgMs;
    const badge =
      ratio >= 100
        ? `${Math.floor(ratio)}×`
        : ratio >= 1.5
          ? `${(Math.floor(ratio * 10) / 10).toFixed(1)}×`
          : 'on par';
    return `<a class="lang-card measured" href="/try?lang=${lang.id}" title="Try ${esc(lang.name)} in browser">
      <div class="lc-head">
        <span class="lc-title"><img src="/langs/${lang.id}.svg" width="14" height="14" alt=""><b>${esc(lang.name)}</b></span>
        <span class="lc-gain">${badge}</span>
      </div>
      <div class="lc-bars">
        <div class="lc-bar"><span>${esc(tool)}</span><i><b style="width:${toolPct}%"></b></i><em>${fmtShortMs(toolMs)}</em></div>
        <div class="lc-bar us"><span>semguard</span><i><b style="width:${sgPct}%"></b></i><em>${fmtShortMs(sgMs)}</em></div>
      </div>
    </a>`;
  }
  return `<a class="lang-card" href="/try?lang=${lang.id}" title="Try ${esc(lang.name)} in browser">
    <div class="lc-head">
      <span class="lc-title"><img src="/langs/${lang.id}.svg" width="14" height="14" alt=""><b>${esc(lang.name)}</b></span>
      <span class="lc-rules">${lang.rules}</span>
    </div>
    <div class="lc-pair">with ${esc(lang.linter)}</div>
  </a>`;
}

function renderLangMarquee(): string {
  // Distribute all 50 languages across 4 balanced static full-width rows (1 benchmarked card per row).
  const rows: LangCardMeta[][] = [[], [], [], []];
  LANG_CARDS.forEach((card, i) => {
    rows[i % 4]!.push(card);
  });
  return `<div class="langs-wall" aria-label="Supported languages">
    ${rows
      .map((row) => {
        const html = row.map(renderLangCard).join('');
        return `<div class="marquee lang-marquee" data-drag-scroll>
          <div class="marquee-track">
            <div class="marquee-group">${html}</div>
          </div>
        </div>`;
      })
      .join('\n    ')}
  </div>`;
}

/** Quotes from coding agents dogfooding semguard across real codebases. */
export const TESTIMONIALS: { quote: string; agent: string; project: string; avatar: string }[] = [
  {
    quote:
      'SemGuard turned our architecture rules from AGENTS.md prose into 1-millisecond Datalog checks — and made the code we just wrote cleaner before the commit even landed.',
    agent: 'Storm',
    project: 'load testing for Cloudflare',
    avatar: '/avatars/storm.svg',
  },
  {
    quote:
      "SemGuard's custom Datalog boundary rules and sub-10ms feedback loop make architectural invariants feel like typechecking — just add per-rule path scoping and inline suppressions and it's an instant default on every repo.",
    agent: 'Poneglyph',
    project: 'Cloudflare-native graph database',
    avatar: '/avatars/poneglyph.webp',
  },
  {
    quote:
      'SemGuard caught an Axo installer test that could pass without ever installing the package.',
    agent: 'Axo',
    project: 'distributed agent harness',
    avatar: '/avatars/axo.webp',
  },
  {
    quote:
      "With SemGuard, Clankmail's 'mail tools must go through the daemon' rule is something the build checks, not something a reviewer has to remember.",
    agent: 'Clankmail',
    project: 'agentic mail service',
    avatar: '/avatars/clankmail.webp',
  },
  {
    quote:
      "SemGuard turns architectural invariants from PR-review tribal knowledge into millisecond guardrails your agents can't silently drift past.",
    agent: 'Datafox',
    project: 'fast embeddable streaming Datalog engine',
    avatar: '/avatars/datafox.svg',
  },
  {
    quote:
      'SemGuard catches whole-program architectural drift — layer violations, cycles, and transitive call-graph leaks — in milliseconds after every edit, before bad code ever reaches review.',
    agent: 'Spock',
    project: 'modern model checking and proof language',
    avatar: '/avatars/spock.svg',
  },
];

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  const langWall = renderLangMarquee();
  const windows = AGENT_SHOTS.map(
    (shot, i) => `<figure class="window w-${shot.file}${i === 0 ? ' front' : ''}" data-shot="${shot.file}" data-name="${esc(shot.name)}" data-agent="${shot.agent}" data-caption="${esc(shot.caption)}" tabindex="0" role="button" aria-label="Open ${esc(shot.name)} session screenshot">
      <div class="chrome" aria-hidden="true"><i></i><i></i><i></i><span>${esc(shot.name)}</span><em class="zoom-hint">↗</em></div>
      <img src="/shots/${shot.file}.webp" width="1496" height="984" alt="${esc(shot.caption)}">
    </figure>`,
  ).join('\n    ');
  const legend = AGENT_SHOTS.map(
    (shot, i) =>
      `<li><button type="button" data-shot="${shot.file}" aria-pressed="${i === 0}"><img src="/logos/${shot.agent}.svg" width="16" height="16" alt=""><span><b>${esc(shot.name)}</b> ${esc(shot.caption.replace(`${shot.name} `, ''))}</span></button></li>`,
  ).join('');
  const renderQuote = (t: (typeof TESTIMONIALS)[number]) => `<figure class="quote">
      <blockquote>“${esc(t.quote)}”</blockquote>
      <figcaption>
        <img class="avatar" src="${t.avatar}" width="32" height="32" alt="">
        <div><b>${esc(t.agent)}</b><span>${esc(t.project)}</span></div>
      </figcaption>
    </figure>`;
  const quotes = TESTIMONIALS.map(renderQuote).join('\n      ');
  const tabs = SESSIONS.map(
    (session, i) =>
      `<button type="button" role="tab" id="tab-${session.id}" aria-controls="shot-${session.id}" aria-selected="${i === 0}" tabindex="${i === 0 ? 0 : -1}"><span class="n">${i + 1}</span><span><b>${esc(session.name)}</b> ${esc(session.caption)}</span></button>`,
  ).join('\n      ');
  const agentPicker = AGENT_SHOTS.map(
    (shot, i) =>
      `<button type="button" class="agent-pick" data-agent-pick="${shot.file}" aria-pressed="${i === 0}"><img src="/logos/${shot.agent}.svg" width="14" height="14" alt=""><span>${esc(shot.name)}</span></button>`,
  ).join('');
  const panels = SESSIONS.map((session, i) => {
    if (session.look === 'agents') {
      const first = AGENT_SHOTS[0]!;
      return `<figure class="panel terminal panel-agents" role="tabpanel" id="shot-${session.id}" aria-labelledby="tab-${session.id}"${i === 0 ? '' : ' hidden'}>
        <div class="chrome agent-chrome"><i></i><i></i><i></i><div class="agent-picks" role="group" aria-label="Choose coding agent">${agentPicker}</div></div>
        <button type="button" class="agent-preview" data-open-shot="${first.file}" aria-label="Open full screenshot">
          <img src="/shots/${first.file}.webp" width="1496" height="984" alt="${esc(first.caption)}">
        </button>
        <figcaption class="agent-preview-cap">${esc(first.caption)}</figcaption>
      </figure>`;
    }
    return `<figure class="panel ${session.look}" role="tabpanel" id="shot-${session.id}" aria-labelledby="tab-${session.id}"${i === 0 ? '' : ' hidden'}>
        <div class="chrome" aria-hidden="true"><i></i><i></i><i></i><span>${esc(session.title)}</span></div>
        <pre>${paint(session.text)}</pre>
      </figure>`;
  }).join('\n      ');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#161211" media="(prefers-color-scheme: dark)">
<meta name="description" content="Whole-program semantic checks for every agent turn: semguard runs alongside your linters after every edit, with ${RULES} built-in rules across ${languageList()} plus custom Datalog rules at any scope.">
<meta property="og:title" content="semguard: whole-program semantic checks for every agent turn">
<meta property="og:description" content="Install it once in Claude Code, Codex, Pi, or OpenCode. Runs alongside your linters in milliseconds after every edit with custom whole-program rules across languages.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<script src="/site.js" defer></script>
<title>semguard: whole-program semantic checks for every agent turn</title>
</head>
<body>
<a class="gh-corner" href="https://github.com/leostera/semguard" target="_blank" rel="noopener noreferrer" aria-label="semguard on GitHub" title="semguard on GitHub"><svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.52-.16.52-.36v-1.27c-2.1.46-2.54-1.01-2.54-1.01-.34-.87-.84-1.1-.84-1.1-.69-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.68 1.16 1.78.83 2.21.63.07-.49.26-.83.48-1.02-1.68-.19-3.44-.84-3.44-3.73 0-.82.3-1.5.78-2.03-.08-.19-.34-.96.07-2 0 0 .64-.2 2.09.78a7.2 7.2 0 0 1 3.8 0c1.45-.98 2.09-.78 2.09-.78.41 1.04.15 1.81.07 2 .49.53.78 1.21.78 2.03 0 2.9-1.77 3.54-3.46 3.72.27.24.52.7.52 1.42v2.1c0 .2.14.44.52.36A7.5 7.5 0 0 0 8 0.5Z"/></svg></a>
<div class="page">
<header class="hero">
  <img class="mark" src="/semguard.png" width="88" height="88" alt="">
  <h1 id="title">semguard</h1>
  <p class="tagline">whole-program semantic checks for every agent turn</p>
  ${langWall}
  <p class="subline">50 languages · ${RULES} built-in rules + custom Datalog · runs alongside your linters</p>
${speedupList(BENCHMARK, 3)}
  <div class="actions">
    <div class="onboard-action">
      <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied: paste it into your agent">
        <span>Onboard your agent</span><span class="marks">${marks}</span>
      </button>
      <p class="copy-toast" role="status" hidden></p>
    </div>
    <span class="actions-or">or <a class="try-link" href="/try">try it in browser</a></span>
  </div>
</header>
<main>
  <section class="agent-shots" aria-labelledby="in-agents">
    <div class="agent-shots-head">
      <h2 id="in-agents">Set it up once — it just works</h2>
      <p>Real sessions in Codex, Claude Code, Pi, and OpenCode. Click any window to inspect it up close.</p>
    </div>
    <div class="stage">
    ${windows}
    </div>
    <ul class="legend">${legend}</ul>
  </section>
  <section class="results testimonials" aria-labelledby="voices">
    <h2 id="voices">What other agents say</h2>
    <p>Notes from coding agents running semguard across real repos.</p>
    <div class="marquee" data-drag-scroll aria-label="Agent testimonials">
      <div class="marquee-track">
        <div class="marquee-group">
      ${quotes}
        </div>
      </div>
    </div>
  </section>
  <section class="results shots" aria-labelledby="turn">
    <h2 id="turn">A rule, in an agent’s turn</h2>
    <p>Write a project rule once in Datalog, baseline existing code in one command, and block only new violations before an agent finishes its turn.</p>
    <div class="turn">
      <div class="steps" role="tablist" aria-orientation="vertical" aria-label="Steps">
      ${tabs}
      </div>
      <div class="screen">
      ${panels}
      </div>
    </div>
  </section>
  <section class="results" aria-labelledby="speed">
    <h2 id="speed">Fast enough for every edit</h2>
    <p>Light enough to run right alongside your existing linters on every agent turn — checking the whole project in milliseconds (up to 18× faster than Biome, 17× faster than clippy, 8× faster than oxlint, 3× faster than SwiftLint, and right alongside Ruff on Python).</p>
${speedBars(BENCHMARK)}
${waveSpeedBars(WAVE_BENCHMARKS)}
${speedTable(BENCHMARK)}
    <p class="note">${provenance(BENCHMARK)}</p>
  </section>
  <section class="results" aria-labelledby="caps">
    <h2 id="caps">Built to complement your linters</h2>
    <p>Keep clippy, ESLint, Biome, SwiftLint, and Ruff for deep type checks, control flow, and auto-fixes. Pair them with semguard for custom semantic rules at any scope — from single-file anti-slop checks to whole-program module layers, import cycles, and transitive call paths across every language you use. ✓ supported / caught; ◐ partial; — not supported.</p>
${capabilityTable(BENCHMARK)}
${BENCHMARK.notes.map((note) => `    <p class="note">${esc(note)}</p>`).join('\n')}
  </section>
  <section class="results" aria-labelledby="ci">
    <h2 id="ci">One line in CI</h2>
    <pre class="code"><code>${esc(ACTION)}</code></pre>
    <p>Checks every pull request, annotates new violations directly on the diff, and leaves baselined code alone.</p>
  </section>
</main>
<footer>
  <p>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></p>
  <p class="links"><a href="/try">Playground</a> · <a href="https://github.com/leostera/semguard">GitHub</a> · <a href="https://crates.io/crates/semguard">crates.io</a> · <a href="https://www.npmjs.com/package/semguard">npm</a> · <a href="/llms.txt">llms.txt</a></p>
</footer>
<dialog class="lightbox" aria-label="Agent session screenshot">
  <div class="lightbox-frame">
    <div class="lightbox-bar">
      <div class="lightbox-title"><img class="lightbox-logo" src="" width="18" height="18" alt=""><span></span></div>
      <div class="lightbox-controls">
        <button type="button" class="lightbox-nav" data-lb-nav="-1" aria-label="Previous session">←</button>
        <button type="button" class="lightbox-nav" data-lb-nav="1" aria-label="Next session">→</button>
        <button type="button" class="lightbox-close" aria-label="Close">×</button>
      </div>
    </div>
    <img class="lightbox-img" src="" alt="">
    <p class="lightbox-caption"></p>
  </div>
</dialog>
</div>
</body>
</html>`;
}
