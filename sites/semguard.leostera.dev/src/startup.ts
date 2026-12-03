/**
 * Focused 4-beat landing page preview at /startup:
 *  1. Hero: mark, name, thesis ("static analysis in the small and the large — fast enough for every edit"), CTA
 *  2. Small <-> Large: one interactive [ File | Package | Repository ] zoom stage
 *  3. Stupid fast on every edit: animated agent-turn edit loop + 48-language Twig benchmark table (FLIP A-Z / Fastest)
 *  4. What other agents say + clean devtool footer
 */
import { esc } from './html.ts';
import { TESTIMONIALS } from './landing.ts';
import { languageList, RULES } from './languages.ts';
import { onboardPrompt } from './onboarding.ts';
import { WAVE_BENCHMARKS, type WaveBenchRow } from './wave-benchmark.ts';

const AGENTS = ['claude', 'codex', 'opencode', 'pi'] as const;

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
  return `<a class="tc-row" href="/try?lang=${row.id}" data-lang="${esc(row.language)}" data-ratio="${gain.ratio.toFixed(2)}" title="Try ${esc(row.language)} in browser">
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

export function startupLanding(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="19" height="19" alt="">`,
  ).join('');

  const sortedBench = [...WAVE_BENCHMARKS].sort((a, b) => a.language.localeCompare(b.language, 'en'));
  const benchRows = sortedBench.map(renderBenchRow).join('\n        ');
  const extras = UNMEASURED.map(
    (l) =>
      `<a class="tc-extra" href="/try?lang=${l.id}"><img src="/langs/${l.id}.svg" width="14" height="14" alt=""><span>${esc(l.name)}</span><small>${l.rules}</small></a>`,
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

  const installCmd = 'curl -fsSL https://semguard.leostera.dev/install.sh | sh';

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#141110" media="(prefers-color-scheme: dark)">
<meta name="description" content="Static program analysis in the small and the large — fast enough to run on every edit tool call across ${languageList()} with ${RULES.toLocaleString('en-US')} built-in rules and custom Datalog.">
<meta property="og:title" content="semguard — static analysis in the small and the large">
<meta property="og:description" content="Check files, packages, whole repositories, and 50 languages in milliseconds on every agent edit.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/startup.css?v=6">
<script src="/startup.js?v=6" defer></script>
<title>semguard — static analysis in the small and the large</title>
</head>
<body>

<div class="corner-tools">
  <button class="corner-btn" id="theme-toggle" type="button" aria-label="Toggle theme" title="Toggle light / dark">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>
  </button>
  <a class="corner-btn" href="https://github.com/leostera/semguard" target="_blank" rel="noopener noreferrer" aria-label="semguard on GitHub" title="semguard on GitHub">
    <svg width="17" height="17" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.52-.16.52-.36v-1.27c-2.1.46-2.54-1.01-2.54-1.01-.34-.87-.84-1.1-.84-1.1-.69-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.68 1.16 1.78.83 2.21.63.07-.49.26-.83.48-1.02-1.68-.19-3.44-.84-3.44-3.73 0-.82.3-1.5.78-2.03-.08-.19-.34-.96.07-2 0 0 .64-.2 2.09.78a7.2 7.2 0 0 1 3.8 0c1.45-.98 2.09-.78 2.09-.78.41 1.04.15 1.81.07 2 .49.53.78 1.21.78 2.03 0 2.9-1.77 3.54-3.46 3.72.27.24.52.7.52 1.42v2.1c0 .2.14.44.52.36A7.5 7.5 0 0 0 8 0.5Z"/></svg>
  </a>
</div>

<div class="page">
  <!-- BEAT 1: HERO -->
  <header class="hero">
    <img class="mark" src="/semguard.png" width="76" height="76" alt="">
    <h1 id="title">semguard</h1>
    <p class="tagline">static analysis in the small and the large — fast enough for every edit</p>
    <p class="subline">50 languages · ${RULES.toLocaleString('en-US')} built-in rules + custom Datalog · runs alongside your linters</p>
    <div class="actions">
      <div class="onboard-action">
        <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied: paste it into your agent">
          <span>Onboard your agent</span><span class="marks">${marks}</span>
        </button>
        <p class="copy-toast" role="status" hidden></p>
      </div>
      <span class="actions-or">or <a class="try-link" href="/try">try it in browser</a></span>
    </div>
    <div class="cli-row">
      <button class="cli-pill" type="button" data-copy="${esc(installCmd)}" data-toast="Copied">
        <span class="cli-p">$</span>
        <code>${esc(installCmd)}</code>
        <span class="cli-copy">Copy</span>
      </button>
    </div>
  </header>

  <main>
    <!-- BEAT 2: IN THE SMALL AND THE LARGE (ONE INTERACTIVE ZOOM STAGE) -->
    <section class="beat" aria-labelledby="scale-heading">
      <div class="beat-head">
        <div>
          <span class="kicker">01 · IN THE SMALL AND THE LARGE</span>
          <h2 id="scale-heading">One engine from a single line to the whole repo.</h2>
          <p>Zoom out from AST defects inside one file to package boundaries and whole-repository dependency graphs across 50 languages.</p>
        </div>
        <div class="zoom-seg" id="zoom-seg" role="tablist" aria-label="Analysis scope" data-active="0">
          <span class="zoom-thumb" aria-hidden="true"></span>
          <button class="zoom-btn active" type="button" role="tab" aria-selected="true" data-zoom="file" data-idx="0">File</button>
          <button class="zoom-btn" type="button" role="tab" aria-selected="false" data-zoom="package" data-idx="1">Package</button>
          <button class="zoom-btn" type="button" role="tab" aria-selected="false" data-zoom="repo" data-idx="2">Repository</button>
        </div>
      </div>

      <div class="zoom-stage" id="zoom-stage">
        <!-- STOP 1: FILE (SMALL) -->
        <div class="zoom-pane active" data-pane="file" data-fixed="false">
          <div class="pane-bar">
            <span class="pane-path">crates/api/src/webhook.rs</span>
            <div class="pane-right">
              <span class="pane-ms" id="file-ms">2.1 ms · AST + comments</span>
              <button class="pane-action" id="file-fix" type="button">Fix defects</button>
            </div>
          </div>
          <div class="code-stage" id="file-stage">
            <div class="code-lines" id="file-lines"></div>
            <canvas class="spark-canvas" id="file-sparks" aria-hidden="true"></canvas>
          </div>
          <div class="pane-foot">
            <span class="pill err" id="file-pill">2 ERRORS</span>
            <span class="foot-msg" id="file-msg"><code>comment-ai-vocabulary</code> + <code>rust/no-unwrap</code> caught locally</span>
          </div>
        </div>

        <!-- STOP 2: PACKAGE (BOUNDARIES + CUSTOM DATALOG) -->
        <div class="zoom-pane" data-pane="package" hidden>
          <div class="pane-bar">
            <span class="pane-path">.semguard/rules/env-chokepoint.dl</span>
            <div class="pane-right">
              <span class="pane-ms">4.8 ms · 64 files in workspace</span>
              <button class="pane-action" id="pkg-sup" type="button">Add inline receipt</button>
            </div>
          </div>
          <div class="pkg-split">
            <pre class="pkg-rule"><code>% Only crates/config may read env vars directly.
% semguard-ignore: reason

env_read(File, Line) :-
  rust:call(File, Line, "std::env::var", _).

violation(File, Line, "read env only in crates/config") :-
  env_read(File, Line),
  !regex_match("^crates/config/", File).

? violation(File, Line, Msg).</code></pre>
            <div class="pkg-files" id="pkg-files">
              <div class="pf-row ok">
                <span class="pf-dot"></span>
                <code>crates/config/src/lib.rs:19</code>
                <span class="pf-tag">allowed</span>
              </div>
              <div class="pf-row bad" id="pf-bad">
                <span class="pf-dot"></span>
                <div>
                  <code>crates/api/src/webhook.rs:66</code>
                  <div class="pf-code" id="pf-code">let key = std::env::var("WEBHOOK_SECRET")?;</div>
                </div>
                <span class="pf-tag" id="pf-tag">violation</span>
              </div>
              <div class="pf-row ok">
                <span class="pf-dot"></span>
                <code>crates/auth/src/session.rs:41</code>
                <span class="pf-tag">clean</span>
              </div>
              <div class="pf-row ok">
                <span class="pf-dot"></span>
                <code>crates/billing/src/stripe.rs:28</code>
                <span class="pf-tag">clean</span>
              </div>
            </div>
          </div>
          <div class="pane-foot">
            <span class="pill err" id="pkg-pill">1 ERROR</span>
            <span class="foot-msg" id="pkg-msg">Custom Datalog enforces package boundaries — suppressible with <code>// semguard: -env-chokepoint -- &lt;reason&gt;</code></span>
          </div>
        </div>

        <!-- STOP 3: REPOSITORY (LARGE · WHOLE-REPO + POLYGLOT GRAPH) -->
        <div class="zoom-pane" data-pane="repo" hidden>
          <div class="pane-bar">
            <span class="pane-path">whole-repo graph · Rust + TypeScript + SQL + YAML + Bash</span>
            <div class="pane-right">
              <span class="pane-ms" id="repo-ms">9.4 ms · 412 files · 1 reparsed</span>
              <button class="pane-action" id="repo-toggle" type="button">Break cycle</button>
            </div>
          </div>
          <canvas class="repo-canvas" id="repo-canvas" aria-label="Interactive whole-repository module graph"></canvas>
          <div class="pane-foot">
            <span class="pill err" id="repo-pill">CYCLE</span>
            <span class="foot-msg" id="repo-msg"><code>structure/no-module-cycles</code> — auth → billing → users → auth · drag nodes to explore</span>
          </div>
        </div>
      </div>
    </section>

    <!-- BEAT 3: STUPID FAST ON EVERY EDIT -->
    <section class="beat" aria-labelledby="speed-heading">
      <div class="beat-head">
        <div>
          <span class="kicker">02 · STUPID FAST ON EVERY EDIT</span>
          <h2 id="speed-heading">Runs inside every <code>edit</code> tool call, not 4 minutes later in CI.</h2>
          <p>When a whole-repo check takes milliseconds instead of seconds, agents fix bad code inside the same turn before it ever hits your diff.</p>
        </div>
        <button class="replay-btn" id="turn-replay" type="button">Replay turn</button>
      </div>

      <!-- Agent Edit-Loop Strip -->
      <div class="turn-card" id="turn-card">
        <div class="turn-lane">
          <span class="lane-name">with semguard</span>
          <div class="lane-steps" id="lane-steps">
            <span class="step s-edit" data-step="0">edit(auth.rs)</span>
            <span class="step-arr">→</span>
            <span class="step s-err" data-step="1">9 ms · ✕ cycle</span>
            <span class="step-arr">→</span>
            <span class="step s-edit" data-step="2">edit(auth.rs)</span>
            <span class="step-arr">→</span>
            <span class="step s-ok" data-step="3">4 ms · ✓ clean</span>
            <span class="step-arr">→</span>
            <span class="step s-done" data-step="4">turn done</span>
          </div>
        </div>
        <div class="turn-lane slow">
          <span class="lane-name">seconds-long linter</span>
          <div class="slow-bar">
            <span class="slow-seg">edit</span>
            <span class="slow-wait">waiting 3–10 s per edit → turned off in agent hooks → caught late in CI</span>
          </div>
        </div>
      </div>

      <!-- 48-language Twig benchmark table -->
      <div class="table-controls">
        <span class="table-caption">48 measured languages on real OSS repos · click any row to run in browser</span>
        <div class="sort-seg" id="sort-seg" role="group" aria-label="Sort languages" data-active="az">
          <span class="sort-thumb" aria-hidden="true"></span>
          <button class="sort-btn active" type="button" data-sort="az">A → Z</button>
          <button class="sort-btn" type="button" data-sort="fast">Fastest</button>
        </div>
      </div>

      <div class="twig-card">
        <div class="tc-rows" id="bench-rows">
        ${benchRows}
        </div>
        <div class="tc-also">
          <span class="tc-also-label">Also supported</span>
          <div class="tc-extras">${extras}</div>
        </div>
      </div>
    </section>

    <!-- BEAT 4: VOICES -->
    <section class="testimonials" aria-labelledby="voices">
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
    <p class="links">
      <a href="/">Minimal view</a> ·
      <a href="/try">Playground</a> ·
      <a href="https://github.com/leostera/semguard">GitHub</a> ·
      <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">Paper</a> ·
      <a href="https://crates.io/crates/semguard">crates.io</a> ·
      <a href="https://www.npmjs.com/package/semguard">npm</a> ·
      <a href="/llms.txt">llms.txt</a>
    </p>
  </footer>
</div>
</body>
</html>`;
}
