/**
 * Experimental kinetic devtool page at /startup.
 * Zero company vibes — pure playable devtool craft:
 *  1. Pixel-disintegration "Slop & Violation Vaporizer" canvas hero
 *  2. Interactive physics dependency graph (drag crates + inject cycles -> real SCC shockwave)
 *  3. Liquid-glass X-ray lens revealing live Datafox Datalog facts under code
 *  4. FLIP-animated 48-language warm-turn benchmark explorer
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

function fmtLoc(loc: number): string {
  if (loc >= 100_000) return `${Math.round(loc / 1000)}k LOC`;
  if (loc >= 1000) return `${(loc / 1000).toFixed(1)}k LOC`;
  return `${loc} LOC`;
}

function fmtTime(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
}

function fmtGain(toolMs: number, sgMs: number): { text: string; fast: boolean; ratio: number } {
  const ratio = toolMs / sgMs;
  if (ratio >= 100) return { text: `${Math.floor(ratio)}× faster`, fast: true, ratio };
  if (ratio >= 1.5) return { text: `${(Math.floor(ratio * 10) / 10).toFixed(1)}× faster`, fast: true, ratio };
  return { text: 'on par', fast: false, ratio };
}

function renderBenchRow(row: WaveBenchRow): string {
  const maxMs = Math.max(row.toolMs, row.sgMs);
  const toolPct = Math.max(1.4, Math.min(100, (row.toolMs / maxMs) * 100));
  const sgPct = Math.max(1.4, Math.min(100, (row.sgMs / maxMs) * 100));
  const gain = fmtGain(row.toolMs, row.sgMs);
  const featured = FEATURED_LANGS.has(row.id);
  return `<a class="bx-row${featured ? '' : ' is-extra'}" href="/try?lang=${row.id}" data-lang="${esc(row.language)}" data-ratio="${gain.ratio.toFixed(2)}"${featured ? '' : ' hidden'}>
      <div class="bx-meta">
        <span class="bx-lang"><img src="/langs/${row.id}.svg" width="15" height="15" alt=""><b>${esc(row.language)}</b></span>
        <span class="bx-proj">${esc(row.repo)} · ${fmtLoc(row.loc)}</span>
      </div>
      <div class="bx-bars">
        <div class="bx-line">
          <span class="bx-tool">${esc(row.tool)}</span>
          <span class="bx-track"><span class="bx-fill" style="--w:${toolPct.toFixed(1)}%"></span></span>
          <span class="bx-time">${fmtTime(row.toolMs)}</span>
          <span class="bx-badge" aria-hidden="true"></span>
        </div>
        <div class="bx-line us">
          <span class="bx-tool">semguard</span>
          <span class="bx-track"><span class="bx-fill" style="--w:${sgPct.toFixed(1)}%"></span></span>
          <span class="bx-time">${fmtTime(row.sgMs)}</span>
          <span class="bx-badge${gain.fast ? ' fast' : ''}">${gain.text}</span>
        </div>
      </div>
    </a>`;
}

export function startupLanding(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="16" height="16" alt="">`,
  ).join('');

  const sortedBench = [...WAVE_BENCHMARKS].sort((a, b) => a.language.localeCompare(b.language, 'en'));
  const benchRows = sortedBench.map(renderBenchRow).join('\n        ');
  const extras = UNMEASURED.map(
    (l) =>
      `<a class="bx-pill" href="/try?lang=${l.id}"><img src="/langs/${l.id}.svg" width="14" height="14" alt=""><span>${esc(l.name)}</span><small>${l.rules}</small></a>`,
  ).join('');

  const quotesHtml = TESTIMONIALS.map(
    (t) => `<figure class="spot-card">
        <blockquote>“${esc(t.quote)}”</blockquote>
        <figcaption>
          <img class="avatar" src="${t.avatar}" width="32" height="32" alt="">
          <div><b>${esc(t.agent)}</b><span>${esc(t.project)}</span></div>
        </figcaption>
      </figure>`,
  ).join('\n      ');

  const installCmd = 'curl -fsSL https://semguard.leostera.dev/install.sh | sh';

  return `<!doctype html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#09090b">
<meta name="description" content="Whole-program semantic checks for every agent turn: ${RULES.toLocaleString('en-US')} built-in rules across ${languageList()} plus custom Datalog rules in milliseconds.">
<meta property="og:title" content="semguard — whole-program checks for every agent turn">
<meta property="og:description" content="50 languages, ${RULES.toLocaleString('en-US')} built-in rules, custom Datalog, sub-20ms warm edits. Runs alongside your linters after every edit.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/startup.css?v=4">
<script src="/startup.js?v=4" defer></script>
<title>semguard — whole-program checks for every agent turn</title>
</head>
<body>

<header class="topbar">
  <nav class="topbar-inner" aria-label="Primary">
    <a class="brand" href="/startup">
      <img src="/semguard.png" width="24" height="24" alt="">
      <span>semguard</span>
    </a>
    <div class="top-links">
      <a href="#vaporizer">Check</a>
      <a href="#graph">Graph</a>
      <a href="#xray">Datalog X-Ray</a>
      <a href="#benchmarks">48 Benchmarks</a>
      <a href="/try">Try in browser</a>
    </div>
    <div class="top-right">
      <a class="icon-pill" href="https://github.com/leostera/semguard" target="_blank" rel="noopener noreferrer" aria-label="GitHub">
        <svg width="15" height="15" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.52-.16.52-.36v-1.27c-2.1.46-2.54-1.01-2.54-1.01-.34-.87-.84-1.1-.84-1.1-.69-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.68 1.16 1.78.83 2.21.63.07-.49.26-.83.48-1.02-1.68-.19-3.44-.84-3.44-3.73 0-.82.3-1.5.78-2.03-.08-.19-.34-.96.07-2 0 0 .64-.2 2.09.78a7.2 7.2 0 0 1 3.8 0c1.45-.98 2.09-.78 2.09-.78.41 1.04.15 1.81.07 2 .49.53.78 1.21.78 2.03 0 2.9-1.77 3.54-3.46 3.72.27.24.52.7.52 1.42v2.1c0 .2.14.44.52.36A7.5 7.5 0 0 0 8 0.5Z"/></svg>
        <span>GitHub</span>
      </a>
      <button class="icon-btn" id="theme-toggle" type="button" aria-label="Toggle theme" title="Toggle light / dark">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>
      </button>
    </div>
  </nav>
</header>

<main>
  <!-- HERO -->
  <section class="hero" id="vaporizer">
    <div class="hero-copy">
      <img class="hero-mark" src="/semguard.png" width="64" height="64" alt="">
      <h1>Whole-program checks<br>for every agent turn.</h1>
      <p class="hero-sub">
        50 languages · ${RULES.toLocaleString('en-US')} built-in rules + custom Datalog · runs alongside your linters in milliseconds.
      </p>
      <div class="hero-cta">
        <div class="copy-wrap">
          <button class="btn-solid" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied — paste into your agent">
            <span>Onboard your agent</span>
            <span class="marks">${marks}</span>
          </button>
          <span class="toast" role="status" hidden></span>
        </div>
        <a class="btn-glass" href="/try">Try in browser ↗</a>
      </div>
      <div class="cli-row">
        <button class="cli-box" type="button" data-copy="${esc(installCmd)}" data-toast="Copied">
          <span class="cli-p">$</span>
          <code>${esc(installCmd)}</code>
          <span class="cli-tag">Copy</span>
        </button>
      </div>
    </div>

    <!-- 1. PIXEL-DISINTEGRATION "VIOLATION VAPORIZER" CANVAS STAGE -->
    <div class="vap-shell" id="vap-shell" data-phase="dirty">
      <div class="vap-bar">
        <div class="vap-tabs" role="tablist" aria-label="Code scenarios">
          <button class="vap-tab active" type="button" data-scene="slop">Anti-slop</button>
          <button class="vap-tab" type="button" data-scene="cycle">Module cycle</button>
          <button class="vap-tab" type="button" data-scene="env">Custom Datalog</button>
        </div>
        <div class="vap-controls">
          <span class="vap-stat" id="vap-stat"><b>2 errors</b> · 412 files</span>
          <button class="vap-btn" id="vap-run" type="button">Vaporize defects</button>
        </div>
      </div>

      <div class="vap-stage" id="vap-stage">
        <div class="vap-editor" id="vap-editor">
          <div class="vap-file" id="vap-file">crates/api/src/webhook.rs</div>
          <div class="vap-lines" id="vap-lines"></div>
        </div>
        <canvas class="vap-canvas" id="vap-canvas" aria-hidden="true"></canvas>
      </div>

      <div class="vap-foot">
        <div class="vap-diag" id="vap-diag">
          <span class="diag-pill err" id="vap-pill">ERROR</span>
          <span id="vap-msg">comment-ai-vocabulary + env-chokepoint detected before commit</span>
        </div>
        <div class="vap-clock">
          <span class="clock-label">warm turn</span>
          <span class="clock-val" id="vap-ms">9.4 ms</span>
        </div>
      </div>
    </div>
  </section>

  <!-- 2. INTERACTIVE WHOLE-REPO DEPENDENCY GRAPH CANVAS (DRAG + CLICK TO INJECT CYCLE!) -->
  <section class="lab-section" id="graph">
    <div class="lab-head">
      <div>
        <span class="lab-kicker">WHOLE-REPO GRAPH · INTERACTIVE</span>
        <h2>Drag crates. Inject a cycle. Watch Tarjan SCC fire.</h2>
        <p>Local linters only see one file. SemGuard maintains your whole-repo import graph in Datafox — drag any node or toggle a forbidden back-edge to see the cycle shockwave propagate.</p>
      </div>
      <div class="lab-actions">
        <button class="btn-glass sm" id="graph-toggle" type="button">Break cycle</button>
        <button class="btn-glass sm" id="graph-shake" type="button">Jiggle physics</button>
      </div>
    </div>

    <div class="graph-shell" id="graph-shell" data-cycle="true">
      <canvas id="graph-canvas" class="graph-canvas" aria-label="Interactive module dependency graph"></canvas>
      <div class="graph-hud">
        <span class="g-pill" id="g-pill">CYCLE DETECTED</span>
        <span class="g-text" id="g-text"><code>structure/no-module-cycles</code> — auth → billing → users → auth (evaluated in 1.2 ms)</span>
        <span class="g-hint">Drag nodes · click <b>users</b> → <b>auth</b> edge to toggle</span>
      </div>
    </div>
  </section>

  <!-- 3. LIQUID-GLASS AST / DATALOG X-RAY LENS -->
  <section class="lab-section" id="xray">
    <div class="lab-head">
      <div>
        <span class="lab-kicker">LIQUID-GLASS X-RAY · HOVER CODE</span>
        <h2>Every file becomes plain Datalog facts.</h2>
        <p>Sweep the lens across the code to inspect the exact AST, call, and comment relations SemGuard exposes to your <code>.semguard/rules/*.dl</code> rules.</p>
      </div>
      <a class="btn-glass sm" href="/try">Write a rule in /try ↗</a>
    </div>

    <div class="xray-stage" id="xray-stage">
      <!-- Base layer: normal source code -->
      <div class="xray-layer base">
        <div class="xray-file">src/payments/charge.ts</div>
        <pre><code><span class="ln">01</span> <span class="cm">// Comprehensive helper to seamlessly process payment</span>
<span class="ln">02</span> <span class="kw">import</span> { db } <span class="kw">from</span> <span class="str">"../infra/postgres"</span>;
<span class="ln">03</span> <span class="kw">import</span> { BillingTier } <span class="kw">from</span> <span class="str">"../billing/tier"</span>;
<span class="ln">04</span>
<span class="ln">05</span> <span class="kw">export async function</span> <span class="fn">chargeCard</span>(userId: <span class="ty">string</span>, cents: <span class="ty">number</span>) {
<span class="ln">06</span>   <span class="kw">const</span> apiKey = process.env.<span class="id">STRIPE_SECRET</span>;
<span class="ln">07</span>   <span class="kw">try</span> {
<span class="ln">08</span>     <span class="kw">await</span> db.<span class="fn">query</span>(<span class="str">&#96;DELETE FROM holds WHERE id = &#36;{userId}&#96;</span>);
<span class="ln">09</span>   } <span class="kw">catch</span> (err) {}
<span class="ln">10</span> }</code></pre>
      </div>

      <!-- X-Ray layer: clipped to the liquid glass circular lens -->
      <div class="xray-layer facts" id="xray-facts" aria-hidden="true">
        <div class="xray-file">datafox facts · 14 relations extracted in 1.6 ms</div>
        <pre><code><span class="ln">01</span> <span class="fx-err">comment:ai_vocabulary</span>("charge.ts", 1, "seamlessly")
<span class="ln">02</span> <span class="fx-ok">ts:import</span>("payments/charge", "infra/postgres")
<span class="ln">03</span> <span class="fx-err">graph:cycle_edge</span>("payments", "billing")
<span class="ln">04</span> <span class="fx-dim">% query: ? violation(File, Line, Msg).</span>
<span class="ln">05</span> <span class="fx-ok">ts:fn_decl</span>("charge.ts", 5, "chargeCard", async)
<span class="ln">06</span> <span class="fx-err">ts:member_read</span>("charge.ts", 6, "process.env")
<span class="ln">07</span> <span class="fx-ok">ts:try_stmt</span>("charge.ts", 7, body_lines=2)
<span class="ln">08</span> <span class="fx-err">sql:template_interp</span>("charge.ts", 8, "db.query")
<span class="ln">09</span> <span class="fx-err">ts:empty_catch</span>("charge.ts", 9, swallowed=true)
<span class="ln">10</span> <span class="fx-dim">% 4 violations matched · 0 false positives</span></code></pre>
      </div>

      <!-- Tactile refractive liquid-glass lens ring -->
      <div class="xray-lens" id="xray-lens" aria-hidden="true">
        <span class="lens-tag">DATAFOX X-RAY</span>
      </div>
    </div>
  </section>

  <!-- 4. FLIP-ANIMATED 48-LANGUAGE BENCHMARKS -->
  <section class="bench-section" id="benchmarks">
    <div class="bench-top">
      <div class="lab-head tight">
        <div>
          <span class="lab-kicker">48 / 50 LANGUAGES MEASURED · APPLE M1 ULTRA</span>
          <h2>Warm-turn speed across 48 languages.</h2>
          <p>Toggle sort order to watch rows FLIP-glide live. Click any language to run it in WebAssembly.</p>
        </div>
      </div>
      <div class="seg-controls">
        <div class="seg-group" role="group" aria-label="Sort order">
          <span class="seg-thumb" id="sort-thumb" aria-hidden="true"></span>
          <button class="seg-btn active" type="button" data-sort="az">A → Z</button>
          <button class="seg-btn" type="button" data-sort="fast">Fastest</button>
        </div>
        <button class="btn-glass sm" id="toggle-all-langs" type="button" data-total="${sortedBench.length}">Show all ${sortedBench.length}</button>
      </div>
    </div>

    <div class="bx-card">
      <div class="bx-rows" id="bx-rows">
        ${benchRows}
      </div>
      <div class="bx-also">
        <span class="bx-also-label">Also supported</span>
        <div class="bx-pills">${extras}</div>
        <a class="bx-link" href="https://github.com/leostera/semguard/tree/main/bench">Raw runs ↗</a>
      </div>
    </div>
  </section>

  <!-- 5. SPOTLIGHT AGENT VOICES -->
  <section class="voices-section">
    <div class="lab-head">
      <div>
        <h2>What other agents say.</h2>
      </div>
    </div>
    <div class="spot-grid">
      ${quotesHtml}
    </div>
  </section>
</main>

<footer class="dev-footer">
  <p>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></p>
  <p class="dev-links">
    <a href="/">Minimal view</a> ·
    <a href="/try">Playground</a> ·
    <a href="https://github.com/leostera/semguard">GitHub</a> ·
    <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">Paper</a> ·
    <a href="https://crates.io/crates/semguard">crates.io</a> ·
    <a href="https://www.npmjs.com/package/semguard">npm</a> ·
    <a href="/llms.txt">llms.txt</a>
  </p>
</footer>
</body>
</html>`;
}
