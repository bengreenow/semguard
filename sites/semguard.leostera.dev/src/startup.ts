/**
 * Startup-style alternative landing page served at /startup.
 * High-contrast editorial hero, interactive diagnostic preview, Datalog rule showcase,
 * agent/CI integration tabs, 48-language warm-turn benchmark table, and testimonials.
 */
import { esc } from './html.ts';
import { TESTIMONIALS } from './landing.ts';
import { languageList, RULES } from './languages.ts';
import { onboardPrompt } from './onboarding.ts';
import { WAVE_BENCHMARKS, type WaveBenchRow } from './wave-benchmark.ts';

const AGENTS = ['claude', 'codex', 'opencode', 'pi'] as const;

const FEATURED_LANGS = new Set([
  'rust',
  'typescript',
  'python',
  'go',
  'swift',
  'c',
  'cpp',
  'java',
  'kotlin',
  'csharp',
  'ruby',
  'bash',
]);

const UNMEASURED = [
  { id: 'carbon', name: 'Carbon', rules: 19 },
  { id: 'verse', name: 'Verse', rules: 22 },
];

const AGENT_TABS: {
  id: string;
  label: string;
  icon?: string;
  title: string;
  caption: string;
  cmd: string;
  snippet: string;
}[] = [
  {
    id: 'claude',
    label: 'Claude Code',
    icon: '/logos/claude.svg',
    title: 'Post-edit hook runs before Claude finishes a turn',
    caption: 'Violations feed straight back into the turn so bad architecture never reaches your diff.',
    cmd: 'semguard init --agent claude',
    snippet: `// .claude/settings.json (auto-configured by semguard init)
{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "semguard hook claude" }] }
    ]
  }
}`,
  },
  {
    id: 'codex',
    label: 'Codex',
    icon: '/logos/codex.svg',
    title: 'Install once as a Codex plugin',
    caption: 'Every edit triggers incremental whole-program checks in under 20 ms via the warm daemon.',
    cmd: 'semguard init --agent codex',
    snippet: `# Codex runs semguard automatically on every turn
$ semguard check
error[env-chokepoint]: std::env::var called outside crates/config/src/lib.rs
  --> crates/worker/src/auth.rs:42:17
   = help: pass Config into verify_token() instead of reading env directly`,
  },
  {
    id: 'pi',
    label: 'Pi',
    icon: '/logos/pi.svg',
    title: 'Native Pi extension + MCP code mode',
    caption: 'Agents query your repo graph directly or fix violations automatically after each tool call.',
    cmd: 'pi install npm:@semguard/pi',
    snippet: `// Works out of the box with semguard.toml
[rules]
packs = ["rust", "typescript", "structure"]

# Add repo-specific invariants in .semguard/rules/*.dl`,
  },
  {
    id: 'opencode',
    label: 'OpenCode',
    icon: '/logos/opencode.svg',
    title: 'Drop-in OpenCode plugin',
    caption: 'Zero config drift: the same rules run in your agent, your editor, and CI.',
    cmd: 'semguard init --agent opencode',
    snippet: `// opencode.json
{
  "plugin": ["opencode-semguard"]
}`,
  },
  {
    id: 'ci',
    label: 'GitHub Actions',
    title: 'Same millisecond binary in CI',
    caption: 'Pin once with one line. Zero language runtimes or JVM required on your runner.',
    cmd: 'uses: leostera/semguard@v0',
    snippet: `# .github/workflows/ci.yml
jobs:
  semguard:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: leostera/semguard@v0`,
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
  const featured = FEATURED_LANGS.has(row.id);
  return `<a class="sb-row${featured ? '' : ' is-extra'}" href="/try?lang=${row.id}"${featured ? '' : ' hidden'}>
      <div class="sb-meta">
        <span class="sb-lang"><img src="/langs/${row.id}.svg" width="15" height="15" alt=""><b>${esc(row.language)}</b></span>
        <span class="sb-proj">${esc(row.repo)} · ${fmtLoc(row.loc)}</span>
      </div>
      <div class="sb-bars">
        <div class="sb-line">
          <span class="sb-tool">${esc(row.tool)}</span>
          <span class="sb-track"><span class="sb-fill" style="width:${toolPct.toFixed(1)}%"></span></span>
          <span class="sb-time">${fmtTime(row.toolMs)}</span>
          <span class="sb-badge" aria-hidden="true"></span>
        </div>
        <div class="sb-line us">
          <span class="sb-tool">semguard</span>
          <span class="sb-track"><span class="sb-fill" style="width:${sgPct.toFixed(1)}%"></span></span>
          <span class="sb-time">${fmtTime(row.sgMs)}</span>
          <span class="sb-badge${gain.fast ? ' fast' : ''}">${gain.text}</span>
        </div>
      </div>
    </a>`;
}

export function startupLanding(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="18" height="18" alt="">`,
  ).join('');

  const sortedBench = [...WAVE_BENCHMARKS].sort((a, b) => a.language.localeCompare(b.language, 'en'));
  const benchRows = sortedBench.map(renderBenchRow).join('\n        ');

  const extras = UNMEASURED.map(
    (l) =>
      `<a class="sb-pill" href="/try?lang=${l.id}"><img src="/langs/${l.id}.svg" width="14" height="14" alt=""><span>${esc(l.name)}</span><small>${l.rules}</small></a>`,
  ).join('');

  const tabsHtml = AGENT_TABS.map(
    (t, i) => `<button class="ag-tab${i === 0 ? ' active' : ''}" type="button" role="tab" aria-selected="${i === 0 ? 'true' : 'false'}" data-tab="${t.id}">${t.icon ? `<img src="${t.icon}" width="16" height="16" alt="">` : ''}${esc(t.label)}</button>`,
  ).join('');

  const panelsHtml = AGENT_TABS.map(
    (t, i) => `<div class="ag-panel${i === 0 ? ' active' : ''}" role="tabpanel" data-panel="${t.id}"${i === 0 ? '' : ' hidden'}>
        <div class="ag-panel-head">
          <div>
            <h3>${esc(t.title)}</h3>
            <p>${esc(t.caption)}</p>
          </div>
          <button class="cmd-chip" type="button" data-copy="${esc(t.cmd)}" data-toast="Copied">
            <code>${esc(t.cmd)}</code>
            <span class="cmd-copy">Copy</span>
          </button>
        </div>
        <pre class="code-box"><code>${esc(t.snippet)}</code></pre>
      </div>`,
  ).join('\n      ');

  const quotesHtml = TESTIMONIALS.map(
    (t) => `<figure class="st-quote">
        <blockquote>“${esc(t.quote)}”</blockquote>
        <figcaption>
          <img class="avatar" src="${t.avatar}" width="32" height="32" alt="">
          <div><b>${esc(t.agent)}</b><span>${esc(t.project)}</span></div>
        </figcaption>
      </figure>`,
  ).join('\n      ');

  const installCmd = 'curl -fsSL https://semguard.leostera.dev/install.sh | sh';

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#120f0e" media="(prefers-color-scheme: dark)">
<meta name="description" content="Whole-program semantic checks for every agent turn: ${RULES} built-in rules across ${languageList()} plus custom Datalog rules in milliseconds.">
<meta property="og:title" content="semguard — Whole-program guardrails for every agent turn">
<meta property="og:description" content="Check module cycles, layer boundaries, and code quality in milliseconds after every agent edit across 50 languages.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/startup.css">
<script src="/startup.js" defer></script>
<title>semguard — Whole-program guardrails for every agent turn</title>
</head>
<body>
<header class="nav-wrap">
  <nav class="nav" aria-label="Primary">
    <a class="brand" href="/startup">
      <img src="/semguard.png" width="26" height="26" alt="">
      <span>semguard</span>
    </a>
    <div class="nav-links">
      <a href="#why">Why whole-program</a>
      <a href="#datalog">Custom rules</a>
      <a href="#agents">Agents &amp; CI</a>
      <a href="#benchmarks">Benchmarks</a>
    </div>
    <div class="nav-cta">
      <a class="nav-gh" href="https://github.com/leostera/semguard" target="_blank" rel="noopener noreferrer" aria-label="GitHub">
        <svg width="17" height="17" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.52-.16.52-.36v-1.27c-2.1.46-2.54-1.01-2.54-1.01-.34-.87-.84-1.1-.84-1.1-.69-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.68 1.16 1.78.83 2.21.63.07-.49.26-.83.48-1.02-1.68-.19-3.44-.84-3.44-3.73 0-.82.3-1.5.78-2.03-.08-.19-.34-.96.07-2 0 0 .64-.2 2.09.78a7.2 7.2 0 0 1 3.8 0c1.45-.98 2.09-.78 2.09-.78.41 1.04.15 1.81.07 2 .49.53.78 1.21.78 2.03 0 2.9-1.77 3.54-3.46 3.72.27.24.52.7.52 1.42v2.1c0 .2.14.44.52.36A7.5 7.5 0 0 0 8 0.5Z"/></svg>
        <span>GitHub</span>
      </a>
      <a class="btn-primary sm" href="/try">Try in browser</a>
    </div>
  </nav>
</header>

<main>
  <section class="hero">
    <div class="hero-copy">
      <div class="eyebrow">
        <span class="dot"></span>
        <span>50 languages · ${RULES.toLocaleString('en-US')} built-in rules · Open source</span>
      </div>
      <h1>Whole-program guardrails for every agent turn.</h1>
      <p class="lead">
        Coding agents drift fast. SemGuard checks module cycles, architectural boundaries, and semantic defects in milliseconds after every edit — running alongside Clippy, Biome, Ruff, and ESLint.
      </p>
      <div class="hero-actions">
        <div class="copy-wrap">
          <button class="btn-primary lg" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied — paste into your agent">
            <span>Onboard your agent</span>
            <span class="btn-marks">${marks}</span>
          </button>
          <span class="toast" role="status" hidden></span>
        </div>
        <a class="btn-ghost lg" href="/try">Try in browser →</a>
      </div>
      <div class="install-strip">
        <button class="install-btn" type="button" data-copy="${esc(installCmd)}" data-toast="Install command copied">
          <span class="prompt">$</span>
          <code>${esc(installCmd)}</code>
          <span class="copy-tag">Copy</span>
        </button>
        <span class="install-alt">or <code>npx semguard</code> · <code>cargo install semguard</code></span>
      </div>
    </div>

    <div class="hero-visual" aria-label="Example whole-program diagnostic output">
      <div class="term">
        <div class="term-bar">
          <span class="term-dots"><i></i><i></i><i></i></span>
          <span class="term-title">semguard check — after agent edit</span>
          <span class="term-pill">9.4 ms</span>
        </div>
        <div class="term-body">
          <div class="diag">
            <div class="diag-head"><span class="sev-err">error[structure/no-module-cycles]</span> <span class="diag-loc">crates/auth/src/session.rs:14</span></div>
            <div class="diag-msg">cyclic dependency across 3 modules: <b>auth</b> → <b>billing</b> → <b>users</b> → <b>auth</b></div>
            <div class="diag-code">
              <span>14</span> <code>use crate::billing::SubscriptionTier;</code>
            </div>
          </div>
          <div class="diag">
            <div class="diag-head"><span class="sev-err">error[env-chokepoint]</span> <span class="diag-loc">crates/api/src/webhook.rs:68</span></div>
            <div class="diag-msg">custom rule: read environment variables only in <b>crates/config</b></div>
            <div class="diag-code">
              <span>68</span> <code>let secret = std::env::var("WEBHOOK_SECRET")?;</code>
            </div>
            <div class="diag-hint">= help: accept &amp;AppConfig or suppress with // semguard: -env-chokepoint -- &lt;reason&gt;</div>
          </div>
          <div class="term-foot">
            <span>2 errors · 412 files checked · 1 file reparsed</span>
            <span class="term-ok">daemon warm</span>
          </div>
        </div>
      </div>
    </div>
  </section>

  <section class="metrics" aria-label="Key numbers">
    <div class="metric">
      <b>50</b>
      <span>languages out of the box</span>
    </div>
    <div class="metric">
      <b>${RULES.toLocaleString('en-US')}</b>
      <span>built-in rules + custom Datalog</span>
    </div>
    <div class="metric">
      <b>&lt; 20 ms</b>
      <span>typical warm edit across 48 repos</span>
    </div>
    <div class="metric">
      <b>Zero</b>
      <span>JVM, Node, or Python runtime needed</span>
    </div>
  </section>

  <section class="section" id="why">
    <div class="section-head">
      <span class="kicker">Why whole-program</span>
      <h2>Stop explaining your architecture in AGENTS.md prose.</h2>
      <p>Local linters only see one file at a time. SemGuard maintains an incremental fact database of your entire repository so invariants stay enforced on every single agent turn.</p>
    </div>
    <div class="pillars">
      <article class="pillar">
        <div class="pillar-num">01</div>
        <h3>Whole-repo graph invariants</h3>
        <p>Catch circular module imports, inverted layer boundaries, and transitive call-graph leaks across crates, packages, and services before code hits review.</p>
      </article>
      <article class="pillar">
        <div class="pillar-num">02</div>
        <h3>Built-in semantic &amp; anti-slop packs</h3>
        <p>Ship with ${RULES.toLocaleString('en-US')} calibrated rules across 50 languages: swallowed errors, SQL interpolation, unsafe casts, resource leaks, and AI comment clutter.</p>
      </article>
      <article class="pillar">
        <div class="pillar-num">03</div>
        <h3>Inline suppressions with receipts</h3>
        <p>Every rule is suppressible with <code>// semguard: -rule -- reason</code>. Rules can require a written justification, never lock engineers out of shipping.</p>
      </article>
    </div>
  </section>

  <section class="section split-section" id="datalog">
    <div class="split-copy">
      <span class="kicker">Custom rules in Datalog</span>
      <h2>Turn any tribal invariant into a 6-line check.</h2>
      <p>Commit rules right alongside your code in <code>.semguard/rules/</code>. Every language exposes its AST, scopes, imports, comments, and cross-file call graph as plain relations.</p>
      <ul class="check-list">
        <li>Query across files, modules, and transitive call chains</li>
        <li>Hot-reloads automatically in the background daemon</li>
        <li>Share rule packs across repositories with one TOML line</li>
      </ul>
      <a class="inline-link" href="/try">Write &amp; run a rule in the browser playground →</a>
    </div>
    <div class="split-code">
      <div class="code-card">
        <div class="code-card-head">
          <span>.semguard/rules/env-chokepoint.dl</span>
          <span class="code-lang">Datalog</span>
        </div>
        <pre><code>% Only config.rs may read environment variables directly.
% semguard-ignore: reason

env_read(File, Line) :-
  rust:call(File, Line, "std::env::var", _).

violation(File, Line, "read env vars only through crates/config") :-
  env_read(File, Line),
  !regex_match("^crates/config/", File).

? violation(File, Line, Msg).</code></pre>
      </div>
    </div>
  </section>

  <section class="section" id="agents">
    <div class="section-head">
      <span class="kicker">Agents &amp; CI</span>
      <h2>Fits every coding agent and every pipeline.</h2>
      <p>One static binary runs locally as a millisecond daemon for your agent and headless in CI on pull requests.</p>
    </div>
    <div class="ag-card">
      <div class="ag-tabs" role="tablist" aria-label="Integrations">
        ${tabsHtml}
      </div>
      ${panelsHtml}
    </div>
  </section>

  <section class="section" id="benchmarks">
    <div class="section-head bench-head">
      <div>
        <span class="kicker">Measured on real OSS repositories</span>
        <h2>Fast enough to run on every single edit.</h2>
        <p>Warm single-edit latency across 48 languages on Apple M1 Ultra — click any language to run it live in WebAssembly.</p>
      </div>
      <button class="btn-ghost sm" type="button" id="toggle-all-langs" data-total="${sortedBench.length}">Show all ${sortedBench.length} languages</button>
    </div>
    <div class="sb-card">
      <div class="sb-rows" id="sb-rows">
        ${benchRows}
      </div>
      <div class="sb-also">
        <span class="sb-also-label">Also supported</span>
        <div class="sb-pills">${extras}</div>
        <a class="sb-method" href="https://github.com/leostera/semguard/tree/main/bench">Methodology &amp; raw runs →</a>
      </div>
    </div>
  </section>

  <section class="section" id="voices">
    <div class="section-head">
      <span class="kicker">In production</span>
      <h2>What other agents say.</h2>
    </div>
    <div class="quote-grid">
      ${quotesHtml}
    </div>
  </section>

  <section class="cta-band">
    <h2>Put SemGuard in the loop in 15 seconds.</h2>
    <p>Works alongside your existing linters. Zero vendor lock-in. Open source.</p>
    <div class="hero-actions">
      <div class="copy-wrap">
        <button class="btn-primary lg" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied — paste into your agent">
          <span>Onboard your agent</span>
          <span class="btn-marks">${marks}</span>
        </button>
        <span class="toast" role="status" hidden></span>
      </div>
      <a class="btn-ghost lg" href="/try">Open browser playground →</a>
    </div>
  </section>
</main>

<footer class="st-footer">
  <div class="st-footer-inner">
    <div class="st-footer-brand">
      <img src="/semguard.png" width="22" height="22" alt="">
      <span>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></span>
    </div>
    <div class="st-footer-links">
      <a href="/">Minimal view</a>
      <a href="/try">Playground</a>
      <a href="https://github.com/leostera/semguard">GitHub</a>
      <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">Paper</a>
      <a href="https://crates.io/crates/semguard">crates.io</a>
      <a href="https://www.npmjs.com/package/semguard">npm</a>
      <a href="/llms.txt">llms.txt</a>
    </div>
  </div>
</footer>
</body>
</html>`;
}
