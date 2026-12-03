/**
 * The homepage: logo, tagline, onboard / try-in-browser CTA, one big Twig-style
 * warm-turn benchmark table across 46 measured languages (+4 also supported),
 * agent testimonials, and footer.
 */
import { esc } from './html.ts';
import { languageList, RULES } from './languages.ts';
import { onboardPrompt } from './onboarding.ts';
import { WAVE_BENCHMARKS, type WaveBenchRow } from './wave-benchmark.ts';

const AGENTS = ['claude', 'codex', 'opencode', 'pi'] as const;

const UNMEASURED_LANGS: { id: string; name: string; rules: number }[] = [
  { id: 'spock', name: 'Spock', rules: 17 },
  { id: 'mojo', name: 'Mojo', rules: 23 },
  { id: 'carbon', name: 'Carbon', rules: 19 },
  { id: 'verse', name: 'Verse', rules: 22 },
];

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

function fmtLoc(loc: number): string {
  if (loc >= 100_000) return `${Math.round(loc / 1000)}k LOC`;
  if (loc >= 1000) return `${(loc / 1000).toFixed(1)}k LOC`;
  return `${loc} LOC`;
}

function fmtTime(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
}

function fmtGain(toolMs: number, sgMs: number): { text: string; fast: boolean } {
  const ratio = toolMs / sgMs;
  if (ratio >= 100) return { text: `${Math.floor(ratio)}× faster`, fast: true };
  if (ratio >= 1.5) return { text: `${(Math.floor(ratio * 10) / 10).toFixed(1)}× faster`, fast: true };
  return { text: 'on par', fast: false };
}

function renderBenchRow(row: WaveBenchRow): string {
  const maxMs = Math.max(row.toolMs, row.sgMs);
  const toolPct = Math.max(1.2, Math.min(100, (row.toolMs / maxMs) * 100));
  const sgPct = Math.max(1.2, Math.min(100, (row.sgMs / maxMs) * 100));
  const gain = fmtGain(row.toolMs, row.sgMs);
  const search = `${row.language} ${row.id} ${row.repo} ${row.tool}`.toLowerCase();
  return `<a class="tc-row" href="/try?lang=${row.id}" data-search="${esc(search)}" title="Try ${esc(row.language)} in browser">
      <div class="tc-meta">
        <span class="tc-lang"><img src="/langs/${row.id}.svg" width="15" height="15" alt=""><b>${esc(row.language)}</b></span>
        <span class="tc-proj">${esc(row.repo)} · ${fmtLoc(row.loc)}</span>
      </div>
      <div class="tc-bars">
        <div class="tc-line">
          <span class="tc-tool">${esc(row.tool)}</span>
          <span class="tc-track"><span class="tc-fill" style="width:${toolPct.toFixed(1)}%"></span></span>
          <span class="tc-time">${fmtTime(row.toolMs)}</span>
          <span class="tc-badge" aria-hidden="true"></span>
        </div>
        <div class="tc-line us">
          <span class="tc-tool">semguard</span>
          <span class="tc-track"><span class="tc-fill" style="width:${sgPct.toFixed(1)}%"></span></span>
          <span class="tc-time">${fmtTime(row.sgMs)}</span>
          <span class="tc-badge${gain.fast ? ' fast' : ''}">${gain.text}</span>
        </div>
      </div>
    </a>`;
}

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  const rows = WAVE_BENCHMARKS.map(renderBenchRow).join('\n    ');
  const extras = UNMEASURED_LANGS.map(
    (l) =>
      `<a class="tc-extra" href="/try?lang=${l.id}" data-search="${esc(l.name.toLowerCase())} ${l.id}"><img src="/langs/${l.id}.svg" width="14" height="14" alt=""><span>${esc(l.name)}</span><small>${l.rules}</small></a>`,
  ).join('');
  const quotes = TESTIMONIALS.map(
    (t) => `<figure class="quote">
      <blockquote>“${esc(t.quote)}”</blockquote>
      <figcaption>
        <img class="avatar" src="${t.avatar}" width="32" height="32" alt="">
        <div><b>${esc(t.agent)}</b><span>${esc(t.project)}</span></div>
      </figcaption>
    </figure>`,
  ).join('\n      ');

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#161211" media="(prefers-color-scheme: dark)">
<meta name="description" content="Whole-program semantic checks for every agent turn: semguard runs alongside your linters after every edit, with ${RULES} built-in rules across ${languageList()} plus custom Datalog rules at any scope.">
<meta property="og:title" content="semguard: whole-program semantic checks for every agent turn">
<meta property="og:description" content="Install it once in Claude Code, Codex, Pi, or OpenCode. Runs alongside your linters in milliseconds after every edit with custom whole-program rules across 50 languages.">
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
  <img class="mark" src="/semguard.png" width="84" height="84" alt="">
  <h1 id="title">semguard</h1>
  <p class="tagline">whole-program semantic checks for every agent turn</p>
  <p class="subline">50 languages · ${RULES} built-in rules + custom Datalog · runs alongside your linters</p>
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
  <section class="bench-section" aria-labelledby="speed">
    <div class="twig-card">
      <div class="tc-head">
        <div class="tc-title">
          <h2 id="speed">Warm turn latency</h2>
          <span class="tc-count">${WAVE_BENCHMARKS.length} languages measured</span>
        </div>
        <div class="tc-tools">
          <input id="lang-filter" class="tc-filter" type="search" placeholder="Filter language or tool…" autocomplete="off" spellcheck="false" aria-label="Filter languages">
          <span class="tc-scale">Incumbent = 100%</span>
        </div>
      </div>
      <div class="tc-rows" id="bench-rows">
    ${rows}
      </div>
      <p class="tc-empty" id="bench-empty" hidden>No matching language.</p>
      <div class="tc-also">
        <span class="tc-also-label">Also supported</span>
        <div class="tc-extras">${extras}</div>
      </div>
    </div>
    <p class="note">Medians of 7 interleaved warm single-edit runs on Apple M1 Ultra · click any row to try it live · <a href="https://github.com/leostera/semguard/tree/main/bench">methodology &amp; raw runs</a>.</p>
  </section>
  <section class="results testimonials" aria-labelledby="voices">
    <h2 id="voices">What other agents say</h2>
    <div class="marquee" data-drag-scroll aria-label="Agent testimonials">
      <div class="marquee-track">
        <div class="marquee-group">
      ${quotes}
        </div>
      </div>
    </div>
  </section>
</main>
<footer>
  <p>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></p>
  <p class="links"><a href="/try">Playground</a> · <a href="https://github.com/leostera/semguard">GitHub</a> · <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">Paper</a> · <a href="https://crates.io/crates/semguard">crates.io</a> · <a href="https://www.npmjs.com/package/semguard">npm</a> · <a href="/llms.txt">llms.txt</a></p>
</footer>
</div>
</body>
</html>`;
}
