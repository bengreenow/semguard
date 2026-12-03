/**
 * Modern dev-tool startup landing page served at /startup.
 * Inspired by LangChain & Semgrep: announcement bar, obsidian hero with live
 * animated graph-wave canvas, ecosystem grid, interactive product UI frame,
 * architecture lifecycle diagrams, 48-language benchmark proof, and multi-column footer.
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

const ECOSYSTEM_STRIP: { label: string; icon: string; sub: string }[] = [
  { label: 'Claude Code', icon: '/logos/claude.svg', sub: 'PostToolUse hook' },
  { label: 'Codex', icon: '/logos/codex.svg', sub: 'Native plugin' },
  { label: 'Pi', icon: '/logos/pi.svg', sub: 'Extension + MCP' },
  { label: 'OpenCode', icon: '/logos/opencode.svg', sub: 'Turn hook' },
  { label: 'Rust', icon: '/langs/rust.svg', sub: 'Alongside Clippy' },
  { label: 'TypeScript', icon: '/langs/typescript.svg', sub: 'Alongside Biome' },
  { label: 'Python', icon: '/langs/python.svg', sub: 'Alongside Ruff' },
  { label: 'Go', icon: '/langs/go.svg', sub: 'Alongside golangci-lint' },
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
    (agent) => `<img src="/logos/${agent}.svg" width="16" height="16" alt="">`,
  ).join('');

  const ecoHtml = ECOSYSTEM_STRIP.map(
    (e) => `<div class="eco-cell">
        <img src="${e.icon}" width="20" height="20" alt="">
        <div><b>${esc(e.label)}</b><span>${esc(e.sub)}</span></div>
      </div>`,
  ).join('\n        ');

  const sortedBench = [...WAVE_BENCHMARKS].sort((a, b) => a.language.localeCompare(b.language, 'en'));
  const benchRows = sortedBench.map(renderBenchRow).join('\n        ');
  const extras = UNMEASURED.map(
    (l) =>
      `<a class="sb-pill" href="/try?lang=${l.id}"><img src="/langs/${l.id}.svg" width="14" height="14" alt=""><span>${esc(l.name)}</span><small>${l.rules}</small></a>`,
  ).join('');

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
<meta name="theme-color" content="#07080a">
<meta name="description" content="Whole-program semantic guardrails for builders and coding agents: ${RULES.toLocaleString('en-US')} built-in rules across ${languageList()} plus custom Datalog rules in milliseconds.">
<meta property="og:title" content="SemGuard — Code Architecture for Builders and Agents">
<meta property="og:description" content="Enforce module boundaries, eliminate cycles, and catch semantic defects on every agent turn across 50 languages in under 20 ms.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/startup.css?v=2">
<script src="/startup.js?v=2" defer></script>
<title>SemGuard — Whole-program guardrails for builders and agents</title>
</head>
<body>

<div class="announce">
  <div class="announce-inner">
    <span>SemGuard now ships with ${RULES.toLocaleString('en-US')} calibrated rules across 50 languages — and runs full repos in WebAssembly.</span>
    <a href="/try">Try in browser ↗</a>
  </div>
</div>

<header class="nav-wrap">
  <nav class="nav" aria-label="Primary">
    <a class="brand" href="/startup">
      <img src="/semguard.png" width="26" height="26" alt="">
      <span>SemGuard</span>
    </a>
    <div class="nav-links">
      <a href="#platform">Platform</a>
      <a href="#lifecycle">Architecture</a>
      <a href="#benchmarks">Benchmarks</a>
      <a href="#voices">Agents</a>
      <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">Paper</a>
    </div>
    <div class="nav-cta">
      <a class="nav-gh" href="https://github.com/leostera/semguard" target="_blank" rel="noopener noreferrer">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.52-.16.52-.36v-1.27c-2.1.46-2.54-1.01-2.54-1.01-.34-.87-.84-1.1-.84-1.1-.69-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.68 1.16 1.78.83 2.21.63.07-.49.26-.83.48-1.02-1.68-.19-3.44-.84-3.44-3.73 0-.82.3-1.5.78-2.03-.08-.19-.34-.96.07-2 0 0 .64-.2 2.09.78a7.2 7.2 0 0 1 3.8 0c1.45-.98 2.09-.78 2.09-.78.41 1.04.15 1.81.07 2 .49.53.78 1.21.78 2.03 0 2.9-1.77 3.54-3.46 3.72.27.24.52.7.52 1.42v2.1c0 .2.14.44.52.36A7.5 7.5 0 0 0 8 0.5Z"/></svg>
        <span>GitHub</span>
      </a>
      <a class="btn-outline-dark sm" href="/try">Try Playground</a>
      <div class="copy-wrap">
        <button class="btn-white sm" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Onboard prompt copied">Onboard agent</button>
        <span class="toast" role="status" hidden></span>
      </div>
    </div>
  </nav>
</header>

<section class="hero-stage">
  <canvas id="graph-wave" class="hero-canvas" aria-hidden="true"></canvas>
  <div class="hero-inner">
    <div class="hero-copy">
      <h1>Own your codebase architecture.</h1>
      <p class="hero-sub">Check, Enforce, and Govern Agent-Written Code in Milliseconds</p>
      <div class="hero-actions">
        <div class="copy-wrap">
          <button class="btn-white lg" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied — paste into your agent">
            <span>Start checking</span>
            <span class="btn-marks">${marks}</span>
          </button>
          <span class="toast" role="status" hidden></span>
        </div>
        <a class="btn-outline-dark lg" href="/try">Try in browser →</a>
      </div>
      <div class="hero-cli">
        <button class="cli-pill" type="button" data-copy="${esc(installCmd)}" data-toast="Copied">
          <span class="cli-prompt">$</span>
          <code>${esc(installCmd)}</code>
          <span class="cli-copy">Copy</span>
        </button>
      </div>
    </div>
  </div>

  <div class="eco-band">
    <p class="eco-label">BUILT FOR EVERY CODING AGENT AND EVERY STACK</p>
    <div class="eco-grid">
      ${ecoHtml}
    </div>
  </div>
</section>

<section class="light-band" id="platform">
  <div class="wrap">
    <div class="section-intro">
      <span class="kicker">WHY SEMGUARD</span>
      <h2>Built for Builders, Enforced on Every Agent Turn</h2>
      <p>Lives where agents and engineers actually work, catching cross-file violations before code ever reaches review — without slowing down your turn loop.</p>
    </div>

    <div class="app-stage">
      <div class="app-frame">
        <aside class="app-side">
          <div class="app-side-brand">
            <img src="/semguard.png" width="18" height="18" alt="">
            <b>semguard</b>
            <span class="live-dot">9.4 ms</span>
          </div>
          <nav class="app-nav" role="tablist" aria-label="Product views">
            <button class="app-nav-item active" type="button" role="tab" aria-selected="true" data-view="findings">
              <span>Findings</span><span class="pill-cnt">3</span>
            </button>
            <button class="app-nav-item" type="button" role="tab" aria-selected="false" data-view="graph">
              <span>Module Graph</span><span class="pill-cnt">412</span>
            </button>
            <button class="app-nav-item" type="button" role="tab" aria-selected="false" data-view="rules">
              <span>Datalog Rules</span><span class="pill-cnt">${RULES}</span>
            </button>
          </nav>
          <div class="app-side-meta">
            <div><span>Workspace</span><b>acme-platform</b></div>
            <div><span>Reparsed</span><b>1 of 412 files</b></div>
            <div><span>Daemon</span><b class="ok-txt">warm · 42 MB</b></div>
          </div>
        </aside>

        <div class="app-main">
          <div class="app-topbar">
            <div class="app-crumb">
              <strong id="app-view-title">Whole-Program Findings</strong>
              <span class="chip-soft">Priority (3)</span>
              <span class="chip-soft muted">All packs (54)</span>
            </div>
            <div class="app-top-right">
              <span class="chip-filter">PostToolUse · auto-check</span>
              <a class="chip-try" href="/try">Open live ↗</a>
            </div>
          </div>

          <div class="app-pane active" data-pane="findings">
            <div class="finding-card">
              <div class="f-head">
                <span class="sev sev-crit">ERROR</span>
                <b>structure/no-module-cycles</b>
                <span class="f-tags">Whole-repo graph · 3 crates · 1.2 ms</span>
              </div>
              <p class="f-desc">Circular dependency introduced across module boundary: <code>auth → billing → users → auth</code>. Break the cycle by moving shared types into <code>crates/domain</code>.</p>
              <div class="f-locs">
                <div><code>crates/auth/src/session.rs:14</code><span>imports crate::billing::SubscriptionTier</span></div>
                <div><code>crates/billing/src/invoice.rs:9</code><span>imports crate::users::AccountId</span></div>
                <div><code>crates/users/src/profile.rs:22</code><span>imports crate::auth::SessionGuard</span></div>
              </div>
            </div>

            <div class="finding-card">
              <div class="f-head">
                <span class="sev sev-crit">ERROR</span>
                <b>custom/env-chokepoint</b>
                <span class="f-tags">Custom Datalog · .semguard/rules/env.dl</span>
              </div>
              <p class="f-desc">Environment variables must only be read in <code>crates/config</code>. Direct <code>std::env::var</code> call bypasses typed configuration validation.</p>
              <div class="f-locs">
                <div><code>crates/api/src/webhook.rs:68</code><span>let secret = std::env::var("WEBHOOK_SECRET")?;</span></div>
              </div>
            </div>

            <div class="finding-card">
              <div class="f-head">
                <span class="sev sev-warn">WARN</span>
                <b>sql/no-delete-without-where</b>
                <span class="f-tags">SQL pack · AST semantic check</span>
              </div>
              <p class="f-desc">Unbounded <code>DELETE FROM sessions</code> statement has no <code>WHERE</code> clause. Add a predicate or suppress inline with <code>-- semguard: -sql/no-delete-without-where -- &lt;reason&gt;</code>.</p>
              <div class="f-locs">
                <div><code>migrations/042_cleanup.sql:11</code><span>DELETE FROM sessions;</span></div>
              </div>
            </div>
          </div>

          <div class="app-pane" data-pane="graph" hidden>
            <div class="graph-stage">
              <svg viewBox="0 0 680 280" class="dag-svg" role="img" aria-label="Module dependency graph highlighting a cycle between auth, billing, and users">
                <defs>
                  <marker id="arr-ok" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="#94a3b8"/></marker>
                  <marker id="arr-err" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="#e0602b"/></marker>
                </defs>
                <path d="M 140 70 L 268 70" stroke="#94a3b8" stroke-width="1.8" fill="none" marker-end="url(#arr-ok)"/>
                <path d="M 380 86 L 468 134" stroke="#e0602b" stroke-width="2.4" stroke-dasharray="6 4" fill="none" marker-end="url(#arr-err)"/>
                <path d="M 468 184 L 380 218" stroke="#e0602b" stroke-width="2.4" stroke-dasharray="6 4" fill="none" marker-end="url(#arr-err)"/>
                <path d="M 324 196 L 324 106" stroke="#e0602b" stroke-width="2.4" stroke-dasharray="6 4" fill="none" marker-end="url(#arr-err)"/>
                <path d="M 140 94 L 268 206" stroke="#94a3b8" stroke-width="1.8" fill="none" marker-end="url(#arr-ok)"/>

                <g transform="translate(24,46)">
                  <rect width="116" height="48" rx="10" fill="#ffffff" stroke="#d5dde6" stroke-width="1.5"/>
                  <text x="58" y="29" text-anchor="middle" font-family="ui-monospace,monospace" font-size="13" fill="#0f172a" font-weight="600">crates/api</text>
                </g>
                <g transform="translate(268,46)">
                  <rect width="112" height="48" rx="10" fill="#fff5f1" stroke="#e0602b" stroke-width="2"/>
                  <text x="56" y="29" text-anchor="middle" font-family="ui-monospace,monospace" font-size="13" fill="#b43c11" font-weight="700">crates/auth</text>
                </g>
                <g transform="translate(472,136)">
                  <rect width="136" height="48" rx="10" fill="#fff5f1" stroke="#e0602b" stroke-width="2"/>
                  <text x="68" y="29" text-anchor="middle" font-family="ui-monospace,monospace" font-size="13" fill="#b43c11" font-weight="700">crates/billing</text>
                </g>
                <g transform="translate(268,200)">
                  <rect width="112" height="48" rx="10" fill="#fff5f1" stroke="#e0602b" stroke-width="2"/>
                  <text x="56" y="29" text-anchor="middle" font-family="ui-monospace,monospace" font-size="13" fill="#b43c11" font-weight="700">crates/users</text>
                </g>
                <g transform="translate(24,200)">
                  <rect width="128" height="48" rx="10" fill="#f8fafc" stroke="#cbd5e1" stroke-width="1.5"/>
                  <text x="64" y="29" text-anchor="middle" font-family="ui-monospace,monospace" font-size="13" fill="#475569" font-weight="600">crates/config</text>
                </g>
              </svg>
              <div class="graph-caption">
                <span class="sev sev-crit">CYCLE DETECTED</span>
                <span>Evaluated across 412 files &amp; 1,840 module edges in <b>1.2 ms</b> via incremental Datalog SCC fixpoint.</span>
              </div>
            </div>
          </div>

          <div class="app-pane" data-pane="rules" hidden>
            <div class="rule-editor">
              <div class="rule-editor-head">
                <span>.semguard/rules/env-chokepoint.dl</span>
                <span>Hot-reloaded · Datalog</span>
              </div>
              <pre><code>% Only crates/config may read environment variables directly.
% semguard-ignore: reason

env_read(File, Line) :-
  rust:call(File, Line, "std::env::var", _).

violation(File, Line, "read env vars only through crates/config") :-
  env_read(File, Line),
  !regex_match("^crates/config/", File).

? violation(File, Line, Msg).</code></pre>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div class="feat-grid">
      <div class="feat-item">
        <div class="feat-icon">
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
        </div>
        <h3>Prevent drift at agentic speed</h3>
        <p>Sub-20 ms incremental checks fire after every edit. Agents fix architectural violations inside the turn instead of opening broken PRs.</p>
      </div>
      <div class="feat-item">
        <div class="feat-icon">
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><circle cx="12" cy="18" r="3"/><line x1="8.6" y1="7.5" x2="15.4" y2="7.5"/><line x1="7.5" y1="8.6" x2="10.8" y2="15.4"/><line x1="16.5" y1="8.6" x2="13.2" y2="15.4"/></svg>
        </div>
        <h3>Whole-program, not single-file</h3>
        <p>Inspect module cycles, forbidden layer dependencies, and transitive call reachability across every file in your repository.</p>
      </div>
      <div class="feat-item">
        <div class="feat-icon">
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
        </div>
        <h3>Your invariants in 6 lines of Datalog</h3>
        <p>Turn tribal review comments and AGENTS.md prose into executable rules checked locally, in your editor, and in CI.</p>
      </div>
      <div class="feat-item">
        <div class="feat-icon">
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><polyline points="9 12 11 14 15 10"/></svg>
        </div>
        <h3>Zero lock-in, works beside every linter</h3>
        <p>Keep Clippy, Biome, Ruff, and ESLint. One native binary adds whole-program semantics with inline <code>// semguard: -rule -- reason</code> receipts.</p>
      </div>
    </div>
  </div>
</section>

<section class="dark-band" id="lifecycle">
  <div class="wrap">
    <div class="dark-intro">
      <h2>Accelerating the<br><span>Agent Engineering Loop</span></h2>
    </div>

    <div class="life-row">
      <div class="life-copy">
        <span class="life-step">01 · CHECK</span>
        <h3>Parse only what changed</h3>
        <p class="life-sub">Incremental AST &amp; symbol extraction across 50 languages in one static Rust binary.</p>
        <ul>
          <li><b>Zero runtimes</b> — no JVM, Node, or Python required on dev machines or CI</li>
          <li><b>Warm daemon</b> — reparses the edited file and reuses cached facts for the rest of the repo</li>
          <li><b>1,421 built-in rules</b> — calibrated against Clippy, Biome, Ruff, ShellCheck, SQLFluff, and zizmor</li>
        </ul>
        <div class="life-chips">
          <a href="/try?lang=rust">Rust ↗</a>
          <a href="/try?lang=typescript">TypeScript ↗</a>
          <a href="/try?lang=python">Python ↗</a>
          <a href="/try?lang=go">Go ↗</a>
        </div>
      </div>
      <div class="life-diagram">
        <div class="diag-box">
          <div class="diag-node muted">Edited file (1)</div>
          <div class="diag-arrow">↓ tree-sitter / syn / oxc (1.8 ms)</div>
          <div class="diag-split">
            <div class="diag-node accent">Incremental Facts</div>
            <div class="diag-node">Cached Repo Graph (411 files)</div>
          </div>
          <div class="diag-arrow">↓ Datafox Datalog Engine (2.4 ms)</div>
          <div class="diag-node ok">Exact Diagnostics → Agent Turn</div>
        </div>
      </div>
    </div>

    <div class="life-row reverse">
      <div class="life-copy">
        <span class="life-step">02 · GOVERN</span>
        <h3>Same rules from laptop to GitHub Actions</h3>
        <p class="life-sub">Commit <code>semguard.toml</code> and <code>.semguard/rules/*.dl</code> once. Every agent and every PR runs the exact same checks.</p>
        <ul>
          <li><b>Agent plugins</b> — first-class hooks for Claude Code, Codex, Pi, and OpenCode</li>
          <li><b>One-line CI</b> — drop <code>uses: leostera/semguard@v0</code> into any workflow</li>
          <li><b>In-browser WASM</b> — paste any GitHub URL into <code>/try</code> to audit repos client-side</li>
        </ul>
        <div class="life-chips">
          <a href="/llms.txt">llms.txt ↗</a>
          <a href="/try">WASM Playground ↗</a>
          <a href="https://github.com/leostera/semguard">GitHub Action ↗</a>
        </div>
      </div>
      <div class="life-diagram">
        <div class="diag-box code-dark">
          <div class="diag-code-head">.github/workflows/ci.yml</div>
          <pre><code>jobs:
  architecture:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: leostera/semguard@v0</code></pre>
          <div class="diag-code-sep">semguard.toml</div>
          <pre><code>[rules]
packs = ["rust", "typescript", "sql", "structure"]</code></pre>
        </div>
      </div>
    </div>
  </div>
</section>

<section class="light-band" id="benchmarks">
  <div class="wrap">
    <div class="bench-head">
      <div>
        <span class="kicker">BENCHMARKS · 48 LANGUAGES MEASURED</span>
        <h2>Fast enough to run on every edit.</h2>
        <p>Warm single-edit latency measured on real open-source repositories against each language's incumbent linter or compiler. Click any row to run it live in WebAssembly.</p>
      </div>
      <button class="btn-outline-light sm" type="button" id="toggle-all-langs" data-total="${sortedBench.length}">Show all ${sortedBench.length} languages</button>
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
  </div>
</section>

<section class="tint-band" id="voices">
  <div class="wrap">
    <div class="section-intro">
      <span class="kicker">IN PRODUCTION</span>
      <h2>Trusted by agents shipping real codebases.</h2>
    </div>
    <div class="quote-grid">
      ${quotesHtml}
    </div>
  </div>
</section>

<section class="closing-cta">
  <div class="wrap closing-inner">
    <h2>Guard every agent turn in 15 seconds.</h2>
    <p>Open source. Native Rust binary. Runs alongside your existing linters across 50 languages.</p>
    <div class="hero-actions center">
      <div class="copy-wrap">
        <button class="btn-white lg" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied — paste into your agent">
          <span>Onboard your agent</span>
          <span class="btn-marks">${marks}</span>
        </button>
        <span class="toast" role="status" hidden></span>
      </div>
      <a class="btn-outline-dark lg" href="/try">Try in browser →</a>
    </div>
  </div>
</section>

<footer class="st-footer">
  <div class="wrap footer-grid">
    <div class="footer-brand">
      <a class="brand" href="/startup">
        <img src="/semguard.png" width="24" height="24" alt="">
        <span>SemGuard</span>
      </a>
      <p>Whole-program semantic guardrails for every coding agent turn. Made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a>.</p>
    </div>
    <div class="footer-col">
      <h4>Product</h4>
      <a href="/try">Browser Playground</a>
      <a href="#benchmarks">48-Language Benchmarks</a>
      <a href="/llms.txt">Agent Onboarding (llms.txt)</a>
      <a href="/">Minimal View</a>
    </div>
    <div class="footer-col">
      <h4>Install</h4>
      <a href="https://github.com/leostera/semguard/releases">GitHub Releases</a>
      <a href="https://crates.io/crates/semguard">crates.io</a>
      <a href="https://www.npmjs.com/package/semguard">npm</a>
      <a href="https://github.com/leostera/semguard#github-actions">GitHub Actions</a>
    </div>
    <div class="footer-col">
      <h4>Research</h4>
      <a href="https://github.com/leostera/semguard/blob/main/paper/semguard.pdf">SemGuard Paper (PDF)</a>
      <a href="https://github.com/leostera/semguard/tree/main/bench">Raw Benchmark Runs</a>
      <a href="https://github.com/leostera/semguard/tree/main/packs">54 Built-in Packs</a>
      <a href="https://github.com/leostera/semguard">Source on GitHub</a>
    </div>
  </div>
</footer>
</body>
</html>`;
}
