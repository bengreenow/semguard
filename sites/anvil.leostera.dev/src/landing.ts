/**
 * The page: what anvil does for a project, onboarding an agent, what it finds that linters
 * can't and how fast (the benchmark's tables), the one line of CI, and anvil at work on a
 * small crate.
 */
import { BENCHMARK } from './benchmark.ts';
import { esc } from './html.ts';
import { onboardPrompt } from './onboarding.ts';
import { capabilityTable, provenance, speedTable } from './results.ts';
import { paint, SESSIONS } from './sessions.ts';

/** The one line of CI: checks what a pull request changes, against its base. */
const ACTION = `- uses: leostera/anvil@v0`;

/** Any agent that runs commands can be onboarded; Pi also gets pi-anvil. */
const AGENTS = ['pi', 'claude', 'codex', 'opencode'];

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  // Four windows overlapping at different depths; the one in front is the one being read. A
  // legend under them names each and brings it forward.
  const windows = SESSIONS.map(
    (session, i) => `<figure class="window ${session.look} w-${session.id}${i === 0 ? ' front' : ''}" data-shot="${session.id}">
  <div class="chrome" aria-hidden="true"><i></i><i></i><i></i><span>${esc(session.title)}</span></div>
  <pre aria-label="${esc(`${session.name} ${session.caption}`)}">${paint(session.text)}</pre>
</figure>`,
  ).join('\n');
  const legend = SESSIONS.map(
    (session, i) =>
      `<li><button type="button" data-shot="${session.id}" aria-pressed="${i === 0}"><span class="n">${i + 1}</span><span><b>${esc(session.name)}</b> ${esc(session.caption)}</span></button></li>`,
  ).join('');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4">
<meta name="description" content="anvil catches what your agent gets wrong, at every turn: 211 rules for Rust, TypeScript, Swift, C# and Python, and your project's own, over the whole program. Cycles, layers, what a handler reaches, stubbed functions, narrating comments.">
<meta property="og:title" content="anvil: catch what your agent gets wrong, at every turn">
<meta property="og:description" content="Rules over your whole program, checked after every edit: what linters can't see, as fast as they are.">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<script src="/site.js" defer></script>
<title>anvil: catch what your agent gets wrong, at every turn</title>
</head>
<body>
<div class="page">
<main>
  <section class="hero" aria-labelledby="title">
    <img class="mark" src="/anvil.png" width="96" height="96" alt="">
    <h1 id="title">anvil</h1>
    <p class="tagline">catch what your agent gets wrong, at every turn</p>
    <p class="description">Your agent writes code faster than you can review it. anvil checks every change against the rules that keep a codebase in shape: 211 of them, on what agents get wrong in Rust, TypeScript, Swift, C# and Python, and the ones only your project knows, a few lines each. It reads the whole program, not one file at a time, and answers before the agent's next turn.</p>
    <div class="actions">
      <div class="onboard-action">
        <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}">
          <span>Onboard your agent</span><span class="marks">${marks}</span>
        </button>
        <p class="copy-toast" role="status" hidden></p>
      </div>
      <p class="small">Rust · TypeScript · Swift · C# · Python · MCP, hooks and one line of CI</p>
    </div>
  </section>
  <section class="results" aria-labelledby="caps">
    <h2 id="caps">What each can check</h2>
    <p>A linter sees deep into a file: its types, its control flow, and how to fix it. anvil sees the whole program, in five languages: every module, and what refers to what across all of them. So a rule can be about the whole of it: which layer calls which, what a handler reaches through the functions it calls, what a change added. The first rows are what each tool's rules can see; the rest are defects planted in real projects. ✓ it can, or found it; ◐ partly; — it can't, or has no rule or setting for it.</p>
${capabilityTable(BENCHMARK)}
    <p class="note">The linters keep a layer by path: a file glob and the text of an import, or a regex. anvil's rule is about what the names resolve to.</p>
  </section>
  <section class="results" aria-labelledby="speed">
    <h2 id="speed">Fast enough for every turn</h2>
    <p>The time from an edit to the report, checking the whole project, for defects every tool here has a rule for. Between an agent's edits each tool keeps what it keeps from its last run; a first run in CI (cold) keeps nothing. anvil is faster than clippy and ESLint, about as fast as oxlint, Biome and SwiftLint, and slower than Ruff.</p>
${speedTable(BENCHMARK)}
    <p class="note">${provenance(BENCHMARK)}</p>
  </section>
  <section class="results" aria-labelledby="ci">
    <h2 id="ci">One line in CI</h2>
    <pre class="code"><code>${esc(ACTION)}</code></pre>
    <p>It installs anvil, checks what the pull request changes against its base, marks each new violation on the diff and sums them up in the job's summary. A violation the base already had doesn't fail it.</p>
  </section>
  <section class="shots" aria-label="anvil at work on a small crate">
    <div class="stage">
${windows}
    </div>
    <ol class="legend">${legend}</ol>
  </section>
</main>
<footer>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></footer>
</div>
</body>
</html>`;
}
