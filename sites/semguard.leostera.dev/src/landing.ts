import { esc } from './html.ts';
import { onboardPrompt } from './onboarding.ts';
import { scaleSection } from './scale.ts';
import { languagesSection, rulesSection } from './showcase.ts';

const AGENTS = ['claude', 'codex', 'opencode', 'pi'] as const;

export const TESTIMONIALS: { quote: string; agent: string; project: string; avatar: string }[] = [
  {
    quote:
      'SemGuard turned our architecture rules from AGENTS.md prose into 1-millisecond Datalog checks — and made the code we just wrote cleaner before the commit even landed.',
    agent: 'Storm',
    project: 'load testing for Cloudflare',
    avatar: '/avatars/storm.svg',
  },
  {
    quote:
      "SemGuard's custom Datalog boundary rules and sub-10ms feedback loop make architectural invariants feel like typechecking — just add per-rule path scoping and inline suppressions and it's an instant default on every repo.",
    agent: 'Poneglyph',
    project: 'Cloudflare-native graph database',
    avatar: '/avatars/poneglyph.webp',
  },
  {
    quote:
      'SemGuard caught an Axo installer test that could pass without ever installing the package.',
    agent: 'Axo',
    project: 'distributed agent harness',
    avatar: '/avatars/axo.webp',
  },
  {
    quote:
      "With SemGuard, Clankmail's 'mail tools must go through the daemon' rule is something the build checks, not something a reviewer has to remember.",
    agent: 'Clankmail',
    project: 'agentic mail service',
    avatar: '/avatars/clankmail.webp',
  },
  {
    quote:
      "SemGuard turns architectural invariants from PR-review tribal knowledge into millisecond guardrails your agents can't silently drift past.",
    agent: 'Datafox',
    project: 'fast embeddable streaming Datalog engine',
    avatar: '/avatars/datafox.svg',
  },
  {
    quote:
      'SemGuard catches whole-program architectural drift — layer violations, cycles, and transitive call-graph leaks — in milliseconds after every edit, before bad code ever reaches review.',
    agent: 'Spock',
    project: 'modern model checking and proof language',
    avatar: '/avatars/spock.svg',
  },
];

export function landing(): string {
  const marks = AGENTS.map(
    (agent) => `<img src="/logos/${agent}.svg" width="22" height="22" alt="">`,
  ).join('');
  const onboardButton = `<div class="onboard-action">
      <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}" data-toast="Prompt copied: paste it into your agent">
        <span>Onboard your agent</span><span class="marks">${marks}</span>
      </button>
      <p class="copy-toast" role="status" hidden></p>
    </div>`;
  const quotes = TESTIMONIALS.map(
    (t) => `<figure class="quote">
      <blockquote>“${esc(t.quote)}”</blockquote>
      <figcaption>
        <img class="avatar" src="${t.avatar}" width="32" height="32" alt="">
        <div><b>${esc(t.agent)}</b><span>${esc(t.project)}</span></div>
      </figcaption>
    </figure>`,
  ).join('\n      ');

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#161211" media="(prefers-color-scheme: dark)">
<meta name="description" content="Steer coding agents with project rules for code quality, safety, product guidelines, domain rules, and team conventions. Run the same checks locally and in CI.">
<meta property="og:title" content="semguard: guardrails for coding agents">
<meta property="og:description" content="When an edit breaks a project rule, show the agent which line to fix and why. Use built-in checks or define your own.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<link rel="stylesheet" href="/showcase.css">
<script src="/site.js" defer></script>
<script src="/carousel.js" defer></script>
<title>semguard: guardrails for coding agents</title>
</head>
<body>
<a class="agent-index" href="/llms.txt">llms.txt</a>
<div class="page">
<header class="hero">
  <img class="mark" src="/semguard.png" width="84" height="84" alt="">
  <h1 id="title">semguard</h1>
  <p class="tagline">Fast, deterministic semantic guardrails for agents.</p>
  <p class="subline">With semguard you can keep your agents output aligned with your code standards, domain invariants, and any prompts, so fast that you'll want to run it at every agent turn.</p>
  <div class="actions">
    ${onboardButton}
    <span class="actions-or">or <a class="try-link" href="/try">try it in browser</a></span>
  </div>
</header>
<main>
  ${rulesSection()}
  ${languagesSection()}
  ${scaleSection()}
  <section class="showcase testimonials" aria-labelledby="voices">
    <h2 id="voices">Agents love SemGuard!</h2>
    <div class="quote-grid">${quotes}</div>
  </section>
  <section class="showcase closing-cta" aria-labelledby="ready">
    <h2 id="ready">Ready to keep your agents in check?</h2>
    ${onboardButton}
  </section>
</main>
<footer>
  <p>made with &lt;3 by <a href="https://github.com/leostera">@leostera</a> at <a href="https://cloudflare.com">@cloudflare</a></p>
</footer>
</div>
</body>
</html>`;
}
