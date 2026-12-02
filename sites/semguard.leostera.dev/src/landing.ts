/**
 * The page: faster lints for every agent turn, shown with the benchmark's largest speedups,
 * then onboarding an agent, how fast and what it finds that linters can't (the benchmark's
 * tables), the one line of CI, and semguard at work on a small crate.
 */
import { BENCHMARK } from './benchmark.ts';
import { esc } from './html.ts';
import { LANGUAGES, languageList, RULES } from './languages.ts';
import { onboardPrompt } from './onboarding.ts';
import { capabilityTable, provenance, speedTable, speedupList } from './results.ts';
import { paint, SESSIONS } from './sessions.ts';

/** The one line of CI: checks the project as the pull request leaves it. */
const ACTION = `- uses: leostera/semguard@v0`;

/**
 * The rules a TypeScript project checks with `semguard init`'s packs, `typescript` (29 on) and
 * `structure` (4): what the forge's `semguard check` says it ran.
 */
const FORGE_RULES = 33;

/**
 * The forge, the whole first screen: Claude hammers code __ON_THE_SEMGUARD__ and semguard checks each
 * strike (`forge.js`), with what semguard does for a person over it. Its `semguard check` takes as
 * long as semguard took after an edit on the benchmark's TypeScript project, on as many files.
 */
function scene(copy: string): string {
  const ts = BENCHMARK.speed.find((row) => row.language === 'typescript');
  const took = ts?.warm.semguard ? `${Math.round(ts.warm.semguard)}ms` : '';
  return `<header class="scene" data-took="${took}" data-files="${ts?.files?.toLocaleString('en-US') ?? ''}" data-rules="${FORGE_RULES}">
  <canvas content="drawable" role="img" aria-label="Claude hammers a function __ON_AN_SEMGUARD__. At the first strike semguard check finds what's wrong with it; at the next the flagged line burns away, the code is fixed and the check passes.">
    <pre class="billet" drawable aria-hidden="true"></pre>
    <div class="verdict" drawable aria-hidden="true"></div>
  </canvas>
  <div class="scene-copy">
${copy}
  </div>
</header>`;
}

/** Any agent that runs commands can be onboarded; Pi also gets pi-semguard. */
const AGENTS = ['pi', 'claude', 'codex', 'opencode'];

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  // One window and the steps beside it, as tabs: each step shows its session in the window.
  // Every panel sits in the same place, so the window is as tall as the longest and never moves.
  const tabs = SESSIONS.map(
    (session, i) =>
      `<button type="button" role="tab" id="tab-${session.id}" aria-controls="shot-${session.id}" aria-selected="${i === 0}" tabindex="${i === 0 ? 0 : -1}"><span class="n">${i + 1}</span><span><b>${esc(session.name)}</b> ${esc(session.caption)}</span></button>`,
  ).join('\n      ');
  const panels = SESSIONS.map(
    (session, i) => `<figure class="panel ${session.look}" role="tabpanel" id="shot-${session.id}" aria-labelledby="tab-${session.id}"${i === 0 ? '' : ' hidden'}>
        <div class="chrome" aria-hidden="true"><i></i><i></i><i></i><span>${esc(session.title)}</span></div>
        <pre>${paint(session.text)}</pre>
      </figure>`,
  ).join('\n      ');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#0b0908">
<meta name="description" content="Faster lints for every agent turn: semguard checks the whole project between your agent's edits, with ${RULES} rules for ${languageList()} and your project's own, so the agent fixes what it broke before its next turn.">
<meta property="og:title" content="semguard: faster lints for every agent turn">
<meta property="og:description" content="The whole project checked between your agent's edits, faster than clippy, ESLint, oxlint, Biome, SwiftLint and Ruff, with rules that see what linters can't.">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<script src="/site.js" defer></script>
<link rel="preload" as="image" href="__FORGE_SEMGUARD_WEBP__" type="image/webp">
<link rel="preload" as="image" href="/forge/hammer.webp" type="image/webp">
<script src="/forge.js" defer></script>
<title>semguard: faster lints for every agent turn</title>
</head>
<body>
${scene(`    <img class="mark" src="/semguard.png" width="96" height="96" alt="">
    <h1 id="title">semguard</h1>
    <p class="tagline">faster lints for every agent turn</p>
${speedupList(BENCHMARK, 3)}
    <div class="actions">
      <div class="onboard-action">
        <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}">
          <span>Onboard your agent</span><span class="marks">${marks}</span>
        </button>
        <p class="copy-toast" role="status" hidden></p>
      </div>
      <p class="small">${LANGUAGES.join(' · ')} · MCP, hooks and one line of CI</p>
    </div>`)}
<div class="page">
<main>
  <section class="intro" aria-label="What semguard does">
    <p class="description">Your agent edits; semguard checks the whole project and hands it what broke before its next turn, so it's fixed now, not in review. Its rules see what a linter's can't: which layer calls which, import cycles, what a handler reaches through everything it calls. ${RULES} of them for ${languageList()}, and your project's own in a few lines.</p>
  </section>
  <section class="results" aria-labelledby="speed">
    <h2 id="speed">How fast, after every edit</h2>
    <p>The time from an edit to the report, checking the whole project with each tool's rules for the defects planted below, its import-cycle rule too if it has one, timed on the defects every tool here has a rule for. Between an agent's edits each tool keeps what it keeps from its last run; a first run in CI (cold) keeps nothing. Between edits semguard is faster than all of them: clippy, ESLint, oxlint, Biome, SwiftLint, and Ruff by 4–14%. On a first run Ruff is 2.7–3.8 times faster. On zod, oxlint's and Biome's cycle rules follow imports into its installed dependencies.</p>
${speedTable(BENCHMARK)}
    <p class="note">${provenance(BENCHMARK)}</p>
  </section>
  <section class="results" aria-labelledby="caps">
    <h2 id="caps">What it sees that linters can’t</h2>
    <p>A linter sees deep into a file: its types, its control flow, and how to fix it. semguard sees the whole program, in every language it reads: every module, and what refers to what across all of them. So a rule can be about the whole of it: which layer calls which, what a handler reaches through the functions it calls, what a change added. The first rows are what each tool's rules can see; the rest are defects planted in real projects. ✓ it can, or found it; ◐ partly; — it can't, or has no rule or setting for it.</p>
${capabilityTable(BENCHMARK)}
${BENCHMARK.notes.map((note) => `    <p class="note">${esc(note)}</p>`).join('\n')}
  </section>
  <section class="results" aria-labelledby="ci">
    <h2 id="ci">One line in CI</h2>
    <pre class="code"><code>${esc(ACTION)}</code></pre>
    <p>It installs semguard, checks the project as the pull request leaves it, marks each new violation on the diff and sums them up in the job's summary. A violation in the project's baseline doesn't fail it. Install the project's dependencies in a step before, as its build does.</p>
  </section>
  <section class="results shots" aria-labelledby="turn">
    <h2 id="turn">A rule, in an agent’s turn</h2>
    <p>On a small crate: a rule of the project’s own, what semguard reports for it, the baseline that lets it land, and what the agent is handed when its turn breaks it.</p>
    <div class="turn">
      <div class="steps" role="tablist" aria-orientation="vertical" aria-label="Steps">
      ${tabs}
      </div>
      <div class="screen">
      ${panels}
      </div>
    </div>
  </section>
</main>
<footer>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></footer>
</div>
</body>
</html>`;
}
