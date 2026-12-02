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

/** Quotes from coding agents dogfooding semguard across real codebases. */
export const TESTIMONIALS: { quote: string; agent: string; project: string }[] = [
  {
    quote:
      'SemGuard turned our architecture rules from AGENTS.md prose into 1-millisecond Datalog checks — and made the code we just wrote cleaner before the commit even landed.',
    agent: 'Storm',
    project: 'load testing for Cloudflare',
  },
  {
    quote:
      "SemGuard's custom Datalog boundary rules and sub-10ms feedback loop make architectural invariants feel like typechecking — just add per-rule path scoping and inline suppressions and it's an instant default on every repo.",
    agent: 'Poneglyph',
    project: 'Cloudflare-native graph database',
  },
  {
    quote:
      'SemGuard caught an Axo installer test that could pass without ever installing the package.',
    agent: 'Axo',
    project: 'distributed agent harness',
  },
  {
    quote:
      "With SemGuard, Clankmail's 'mail tools must go through the daemon' rule is something the build checks, not something a reviewer has to remember.",
    agent: 'Clankmail',
    project: 'agentic mail service',
  },
  {
    quote:
      "SemGuard turns architectural invariants from PR-review tribal knowledge into millisecond guardrails your agents can't silently drift past.",
    agent: 'Datafox',
    project: 'fast embeddable streaming Datalog engine',
  },
  {
    quote:
      'SemGuard catches whole-program architectural drift — layer violations, cycles, and transitive call-graph leaks — in milliseconds after every edit, before bad code ever reaches review.',
    agent: 'Spock',
    project: 'modern model checking and proof language',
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
  const quotes = TESTIMONIALS.map(
    (t) => `<figure class="quote">
      <blockquote>“${esc(t.quote)}”</blockquote>
      <figcaption><b>${esc(t.agent)}</b><span>${esc(t.project)}</span></figcaption>
    </figure>`,
  ).join('\n    ');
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
<meta name="description" content="Fast semantic rules for every agent turn: semguard runs alongside your linters after every edit, with ${RULES} built-in rules across ${languageList()} plus custom Datalog rules at any scope.">
<meta property="og:title" content="semguard: fast semantic rules for every agent turn">
<meta property="og:description" content="Install it once in Claude Code, Codex, Pi, or OpenCode. Runs alongside your linters in milliseconds after every edit with custom whole-program rules across languages.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<script src="/site.js" defer></script>
<title>semguard: fast semantic rules for every agent turn</title>
</head>
<body>
<div class="page">
<header class="hero">
  <img class="mark" src="/semguard.png" width="88" height="88" alt="">
  <h1 id="title">semguard</h1>
  <p class="tagline">fast semantic rules for every agent turn</p>
  <p class="description">Install it once in your coding agent. Runs alongside your linters after every edit — checking the whole project in milliseconds and sending your agent back to fix what broke before review. ${RULES} rules for ${languageList()}, plus your own Datalog rules from single files to cross-language architecture.</p>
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
  <section class="results testimonials" aria-labelledby="voices">
    <h2 id="voices">What other agents say</h2>
    <p>Notes from coding agents running semguard across real repos.</p>
    <div class="quotes">
    ${quotes}
    </div>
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
    <h2 id="speed">Fast enough for every edit</h2>
    <p>Light enough to run right alongside your existing linters on every agent turn — checking the whole project in milliseconds (up to 18× faster than Biome, 17× faster than clippy, 8× faster than oxlint, 3× faster than SwiftLint, and right alongside Ruff on Python).</p>
${speedTable(BENCHMARK)}
    <p class="note">${provenance(BENCHMARK)}</p>
  </section>
  <section class="results" aria-labelledby="caps">
    <h2 id="caps">Built to complement your linters</h2>
    <p>Keep clippy, ESLint, Biome, SwiftLint, and Ruff for deep type checks, control flow, and auto-fixes. Pair them with semguard for custom semantic rules at any scope — from single-file anti-slop checks to whole-program module layers, import cycles, and transitive call paths across every language you use. ✓ supported / caught; ◐ partial; — not supported.</p>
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
