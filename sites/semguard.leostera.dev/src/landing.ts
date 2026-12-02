/**
 * The semguard landing page: warm paper, the shield mark, headline speedups, 1-click agent
 * onboarding + install, semguard in an agent's turn, benchmark tables, and one line of CI.
 */
import { BENCHMARK } from './benchmark.ts';
import { esc } from './html.ts';
import { LANGUAGES, languageList, RULES } from './languages.ts';
import { onboardPrompt } from './onboarding.ts';
import { capabilityTable, provenance, speedTable, speedupList } from './results.ts';
import { paint, SESSIONS } from './sessions.ts';

/** The one line of CI: checks the project as the pull request leaves it. */
const ACTION = `- uses: leostera/semguard@v0`;

/** Any agent that runs commands can be onboarded; plugins ship for all four. */
const AGENTS = ['pi', 'claude', 'codex', 'opencode'];

const INSTALLS = [
  { id: 'cargo', label: 'cargo', cmd: 'cargo install semguard' },
  { id: 'npm', label: 'npm', cmd: 'npx semguard check' },
  {
    id: 'curl',
    label: 'curl',
    cmd: 'curl -fsSL https://raw.githubusercontent.com/leostera/semguard/main/scripts/install.sh | sh',
  },
];

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  const installTabs = INSTALLS.map(
    (item, i) =>
      `<button type="button" class="install-tab" data-install-cmd="${esc(item.cmd)}" aria-pressed="${i === 0}">${esc(item.label)}</button>`,
  ).join('');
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
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#161211" media="(prefers-color-scheme: dark)">
<meta name="description" content="Faster semantic lints for every agent turn: semguard checks the whole project between your agent's edits, with ${RULES} rules for ${languageList()} and your project's own in Datalog.">
<meta property="og:title" content="semguard: faster semantic lints for every agent turn">
<meta property="og:description" content="The whole project checked between your agent's edits, faster than clippy, ESLint, oxlint, Biome, SwiftLint and Ruff, with rules that see what linters can't.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<script src="/site.js" defer></script>
<title>semguard: faster semantic lints for every agent turn</title>
</head>
<body>
<div class="page">
<header class="hero">
  <img class="mark" src="/semguard.png" width="88" height="88" alt="">
  <h1 id="title">semguard</h1>
  <p class="tagline">faster semantic lints for every agent turn</p>
  <p class="description">Your agent edits; semguard checks the whole project and hands it what broke before its next turn, so it’s fixed now, not in review. ${RULES} rules for ${languageList()}, plus your project’s own in a few lines of Datalog.</p>
${speedupList(BENCHMARK, 3)}
  <div class="actions">
    <div class="onboard-action">
      <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied: paste it into your agent">
        <span>Onboard your agent</span><span class="marks">${marks}</span>
      </button>
      <p class="copy-toast" role="status" hidden></p>
    </div>
    <div class="install" aria-label="Install semguard">
      <div class="install-tabs" role="group" aria-label="Install method">${installTabs}</div>
      <div class="install-cmd-wrap">
        <code class="install-cmd">${esc(INSTALLS[0]!.cmd)}</code>
        <button type="button" class="install-copy" data-copy="${esc(INSTALLS[0]!.cmd)}" data-toast="Command copied">Copy</button>
        <p class="copy-toast" role="status" hidden></p>
      </div>
    </div>
    <p class="small">${LANGUAGES.join(' · ')} · MCP, hooks and one line of CI</p>
  </div>
</header>
<main>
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
</main>
<footer>
  <p>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></p>
  <p class="links"><a href="https://github.com/leostera/semguard">GitHub</a> · <a href="https://crates.io/crates/semguard">crates.io</a> · <a href="/llms.txt">llms.txt</a></p>
</footer>
</div>
</body>
</html>`;
}
