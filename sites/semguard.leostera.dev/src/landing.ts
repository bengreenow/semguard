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
    cmd: 'curl -fsSL https://semguard.leostera.dev/install.sh | sh',
  },
];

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

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  const installTabs = INSTALLS.map(
    (item, i) =>
      `<button type="button" class="install-tab" data-install-cmd="${esc(item.cmd)}" aria-pressed="${i === 0}">${esc(item.label)}</button>`,
  ).join('');
  const windows = AGENT_SHOTS.map(
    (shot, i) => `<figure class="window w-${shot.file}${i === 0 ? ' front' : ''}" data-shot="${shot.file}">
      <div class="chrome" aria-hidden="true"><i></i><i></i><i></i><span>${esc(shot.name)}</span></div>
      <img src="/shots/${shot.file}.webp" width="1496" height="984" alt="${esc(shot.caption)}">
    </figure>`,
  ).join('\n    ');
  const legend = AGENT_SHOTS.map(
    (shot, i) =>
      `<li><button type="button" data-shot="${shot.file}" aria-pressed="${i === 0}"><img src="/logos/${shot.agent}.svg" width="16" height="16" alt=""><span><b>${esc(shot.name)}</b> ${esc(shot.caption.replace(`${shot.name} `, ''))}</span></button></li>`,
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
<meta name="description" content="Faster semantic lints for every agent turn: semguard checks the whole project automatically between edits, with ${RULES} built-in rules across ${languageList()} plus your project's own in Datalog.">
<meta property="og:title" content="semguard: faster semantic lints for every agent turn">
<meta property="og:description" content="Install it once in Claude Code, Codex, Pi, or OpenCode. semguard checks your whole project in milliseconds after every edit and sends the agent back to fix what broke.">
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
  <p class="description">Install it once in your coding agent. After every edit, semguard checks the whole project in milliseconds and sends your agent back to fix what broke — before it ever reaches review. ${RULES} rules for ${languageList()}, plus your own in Datalog.</p>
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
    <p class="small">${LANGUAGES.join(' · ')} · works automatically in your agent and CI</p>
  </div>
</header>
<main>
  <section class="agent-shots" aria-labelledby="in-agents">
    <div class="agent-shots-head">
      <h2 id="in-agents">Set it up once — it just works</h2>
      <p>Real sessions in Codex, Claude Code, Pi, and OpenCode. No manual commands: semguard catches violations at the end of a turn and the agent fixes them on its own.</p>
    </div>
    <div class="stage">
    ${windows}
    </div>
    <ul class="legend">${legend}</ul>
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
    <h2 id="speed">How fast, after every edit</h2>
    <p>After an edit, semguard checks the whole project in milliseconds — up to 18× faster than Biome, 17× faster than clippy, 8× faster than oxlint, 3× faster than SwiftLint, and right alongside Ruff on Python.</p>
${speedTable(BENCHMARK)}
    <p class="note">${provenance(BENCHMARK)}</p>
  </section>
  <section class="results" aria-labelledby="caps">
    <h2 id="caps">What it sees that linters can’t</h2>
    <p>Linters check one file at a time. semguard builds the whole program graph across every language it reads, so a single rule can guard module boundaries, import cycles, and transitive call paths. ✓ supported / caught; ◐ partial; — not supported.</p>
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
  <p class="links"><a href="https://github.com/leostera/semguard">GitHub</a> · <a href="https://crates.io/crates/semguard">crates.io</a> · <a href="https://www.npmjs.com/package/semguard">npm</a> · <a href="/llms.txt">llms.txt</a></p>
</footer>
</div>
</body>
</html>`;
}
