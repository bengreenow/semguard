/**
 * Kinetic devtool landing page at /startup — inspired by transitions.dev & html-in-canvas.dev.
 * Interactive 3D isometric depth stage, 4 playable micro-demo cards (3D odometer drum,
 * spring card resize, blur state swap, inline suppression pop), FLIP-animated 48-language
 * benchmark explorer, and spotlight testimonial cards. Zero corporate vibes.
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
<meta property="og:title" content="semguard — whole-program checks at edit speed">
<meta property="og:description" content="50 languages, ${RULES.toLocaleString('en-US')} built-in rules, custom Datalog, sub-20ms warm edits. Runs alongside your linters after every agent turn.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/startup.css?v=3">
<script src="/startup.js?v=3" defer></script>
<title>semguard — whole-program checks at edit speed</title>
</head>
<body>

<header class="topbar">
  <nav class="topbar-inner" aria-label="Primary">
    <a class="brand" href="/startup">
      <img src="/semguard.png" width="24" height="24" alt="">
      <span>semguard</span>
      <span class="ver-tag">50 langs</span>
    </a>
    <div class="top-links">
      <a href="#demos">Playground cards</a>
      <a href="#benchmarks">Benchmarks</a>
      <a href="/try">WASM Try</a>
      <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">Paper</a>
    </div>
    <div class="top-right">
      <a class="icon-pill" href="https://github.com/leostera/semguard" target="_blank" rel="noopener noreferrer" aria-label="GitHub">
        <svg width="15" height="15" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.52-.16.52-.36v-1.27c-2.1.46-2.54-1.01-2.54-1.01-.34-.87-.84-1.1-.84-1.1-.69-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.68 1.16 1.78.83 2.21.63.07-.49.26-.83.48-1.02-1.68-.19-3.44-.84-3.44-3.73 0-.82.3-1.5.78-2.03-.08-.19-.34-.96.07-2 0 0 .64-.2 2.09.78a7.2 7.2 0 0 1 3.8 0c1.45-.98 2.09-.78 2.09-.78.41 1.04.15 1.81.07 2 .49.53.78 1.21.78 2.03 0 2.9-1.77 3.54-3.46 3.72.27.24.52.7.52 1.42v2.1c0 .2.14.44.52.36A7.5 7.5 0 0 0 8 0.5Z"/></svg>
        <span>GitHub</span>
      </a>
      <button class="icon-btn" id="theme-toggle" type="button" aria-label="Toggle light or dark mode" title="Toggle theme">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>
      </button>
    </div>
  </nav>
</header>

<main>
  <section class="hero">
    <canvas id="bg-grid" class="hero-canvas" aria-hidden="true"></canvas>

    <div class="hero-header">
      <div class="live-chip">
        <span class="pulse"></span>
        <span>${RULES.toLocaleString('en-US')} rules · 50 languages · Datafox Datalog · sub-20ms daemon</span>
      </div>
      <h1>Whole-program checks<br>at edit speed.</h1>
      <p class="hero-sub">
        <code>semguard</code> runs alongside your linters after every agent turn — catching module cycles, layer leaks, and anti-slop defects across the whole repo in milliseconds.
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

    <!-- Interactive 3D Isometric Depth Scene (html-in-canvas.dev × transitions.dev craft) -->
    <div class="stage-shell" id="iso-shell" data-state="broken">
      <div class="stage-hud">
        <span class="hud-pill"><i class="hud-dot"></i> Live · isometric fact pipeline</span>
        <div class="hud-controls">
          <span class="hud-dim">412 files · 1 reparsed · <b id="hud-ms">9.4 ms</b></span>
          <button class="hud-toggle" id="iso-toggle" type="button">Fix cycle</button>
        </div>
      </div>

      <div class="iso-viewport" id="iso-viewport">
        <div class="iso-world" id="iso-world">
          <svg class="iso-wires" viewBox="0 0 920 420" aria-hidden="true">
            <defs>
              <linearGradient id="wire-grad" x1="0%" y1="0%" x2="100%" y2="0%">
                <stop offset="0%" stop-color="#e0602b" stop-opacity="0.2"/>
                <stop offset="50%" stop-color="#e0602b" stop-opacity="0.95"/>
                <stop offset="100%" stop-color="#fb923c" stop-opacity="0.35"/>
              </linearGradient>
              <linearGradient id="wire-ok" x1="0%" y1="0%" x2="100%" y2="0%">
                <stop offset="0%" stop-color="#34d399" stop-opacity="0.2"/>
                <stop offset="50%" stop-color="#34d399" stop-opacity="0.95"/>
                <stop offset="100%" stop-color="#6ee7b7" stop-opacity="0.35"/>
              </linearGradient>
            </defs>
            <path class="wire-path" d="M 270 150 C 370 120, 410 190, 480 185" fill="none" stroke-width="2" stroke-dasharray="6 6"/>
            <path class="wire-path" d="M 555 215 C 625 225, 650 260, 710 250" fill="none" stroke-width="2" stroke-dasharray="6 6"/>
          </svg>

          <!-- Plane 1: Edited Source -->
          <div class="plane plane-1">
            <div class="plane-bar"><span>crates/auth/src/session.rs</span><em>edited</em></div>
            <pre><code>12  use crate::domain::UserId;
13  use crate::token::Claims;
<span class="diff-line" id="iso-diff-line">14 +use crate::billing::Tier;</span>
15  pub fn verify(c: &amp;Claims) -&gt; bool {</code></pre>
            <span class="blueprint-dim">parse · 1.8 ms</span>
          </div>

          <!-- Plane 2: Datalog Rule -->
          <div class="plane plane-2">
            <div class="plane-bar"><span>structure/no-module-cycles.dl</span><em>datafox</em></div>
            <pre><code>reach(A, B) :- import(A, B).
reach(A, C) :- reach(A, B), import(B, C).
cycle(A, B) :- reach(A, B), reach(B, A).
? cycle(A, B).</code></pre>
            <span class="blueprint-dim">fixpoint · 1.2 ms</span>
          </div>

          <!-- Plane 3: Crisp Front Verdict -->
          <div class="plane plane-3" id="iso-verdict">
            <div class="verdict-head">
              <span class="v-badge" id="v-badge">ERROR</span>
              <span class="v-rule" id="v-rule">structure/no-module-cycles</span>
              <span class="v-ms" id="v-ms">9.4 ms</span>
            </div>
            <p class="v-msg" id="v-msg">Cycle across 3 crates: <b>auth</b> → <b>billing</b> → <b>users</b> → <b>auth</b></p>
            <div class="v-nodes" id="v-nodes">
              <span>auth</span><i>→</i><span>billing</span><i>→</i><span>users</span><i>→</i><span>auth</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- Playable transitions.dev-style 4-card craft deck -->
  <section class="deck-section" id="demos">
    <div class="sec-head">
      <h2>Interactive mechanics.</h2>
      <p>Click any card to trigger the real loop — millisecond incremental checks, cycle detection, turn feedback, and inline suppression receipts.</p>
    </div>

    <div class="deck-grid">
      <!-- Card 1: 3D Number Drum Speed Comparison -->
      <article class="demo-card">
        <div class="demo-stage">
          <div class="drum-meta" id="drum-label">Rust · ripgrep (50k LOC)</div>
          <div class="drum-row">
            <div class="drum-col">
              <span class="drum-tag" id="drum-tool">clippy</span>
              <div class="drum-num muted" id="drum-inc">4,380<span>ms</span></div>
            </div>
            <span class="drum-vs">→</span>
            <div class="drum-col">
              <span class="drum-tag ember">semguard</span>
              <div class="drum-num" id="drum-sg">250<span>ms</span></div>
            </div>
          </div>
          <div class="drum-ratio" id="drum-ratio">17.5× faster</div>
          <button class="demo-btn" id="btn-drum" type="button">Next language</button>
        </div>
        <div class="demo-foot">
          <b>Warm-turn speed</b>
          <span>48 real OSS repos measured</span>
        </div>
      </article>

      <!-- Card 2: Spring Card Resize (Cycle Injection) -->
      <article class="demo-card">
        <div class="demo-stage">
          <div class="resize-box" id="resize-box" data-open="false">
            <div class="rb-top">
              <span class="rb-dot" id="rb-dot"></span>
              <b id="rb-title">Module graph clean</b>
              <span class="rb-ms" id="rb-ms">4.1 ms</span>
            </div>
            <div class="rb-expand" id="rb-expand">
              <div class="rb-inner">
                <code>error[no-module-cycles]</code>
                <p>auth → billing → users → auth</p>
              </div>
            </div>
          </div>
          <button class="demo-btn" id="btn-resize" type="button">Inject cycle</button>
        </div>
        <div class="demo-foot">
          <b>Whole-repo graph</b>
          <span>Catches cross-crate cycles live</span>
        </div>
      </article>

      <!-- Card 3: Blur Text State Swap (Agent Turn Loop) -->
      <article class="demo-card">
        <div class="demo-stage">
          <div class="swap-stage">
            <span class="swap-step" id="swap-step">STEP 1 / 4</span>
            <div class="swap-text" id="swap-text">Agent edited webhook.rs</div>
            <div class="swap-sub" id="swap-sub">PostToolUse hook fired automatically</div>
          </div>
          <button class="demo-btn" id="btn-swap" type="button">Step turn</button>
        </div>
        <div class="demo-foot">
          <b>Turn-loop states</b>
          <span>Runs before the agent finishes</span>
        </div>
      </article>

      <!-- Card 4: Inline Suppression Pop-in -->
      <article class="demo-card">
        <div class="demo-stage">
          <div class="sup-box" id="sup-box" data-sup="false">
            <div class="sup-badge" id="sup-badge">1 ERROR</div>
            <pre class="sup-code"><span class="sup-comment" id="sup-comment">// semguard: -env-chokepoint -- boot</span>
<code>let k = std::env::var("KEY")?;</code></pre>
          </div>
          <button class="demo-btn" id="btn-sup" type="button">Suppress with reason</button>
        </div>
        <div class="demo-foot">
          <b>Inline receipts</b>
          <span>Never locks engineers out</span>
        </div>
      </article>
    </div>
  </section>

  <!-- FLIP-animated 48-language Benchmark Explorer -->
  <section class="bench-section" id="benchmarks">
    <div class="bench-top">
      <div class="sec-head tight">
        <h2>48 languages, measured warm.</h2>
        <p>Toggle sort order to watch rows FLIP-glide live. Click any language to run it in WebAssembly.</p>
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

  <!-- Spotlight Testimonials -->
  <section class="voices-section">
    <div class="sec-head">
      <h2>What other agents say.</h2>
    </div>
    <div class="spot-grid" id="spot-grid">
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
