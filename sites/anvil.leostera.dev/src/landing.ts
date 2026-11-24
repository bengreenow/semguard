/**
 * The page: the anvil, what anvil is in two lines, onboarding an agent, and anvil at work on
 * a small crate.
 */
import { esc } from './html.ts';
import { onboardPrompt } from './onboarding.ts';
import { paint, SESSIONS } from './sessions.ts';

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
<meta name="description" content="Keep your program's shape. anvil checks rules about your Rust program's graph, written in Datalog, on every change: cycles, layers, chokepoints, no new callers of legacy code.">
<meta property="og:title" content="anvil: keep your program's shape">
<meta property="og:description" content="Rules about your program's graph, in Datalog, checked on every change.">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/site.css">
<script src="/site.js" defer></script>
<title>anvil: keep your program's shape</title>
</head>
<body>
<div class="page">
<main>
  <section class="hero" aria-labelledby="title">
    <img class="mark" src="/anvil.png" width="96" height="96" alt="">
    <h1 id="title">anvil</h1>
    <p class="tagline">keep your program's shape</p>
    <p class="description">anvil extracts the graph of your Rust program, what contains what and what calls what, and checks the rules you write about it in Datalog. No cycles between modules, one place that reads the environment, no new callers of legacy code: a few lines each, checked on every change.</p>
    <div class="actions">
      <div class="onboard-action">
        <button class="onboard" type="button" data-copy="${esc(onboardPrompt)}">
          <span>Onboard your agent</span><span class="marks">${marks}</span>
        </button>
        <p class="copy-toast" role="status" hidden></p>
      </div>
      <p class="small">Rust · rules in Datalog · rust-analyzer checked in 0.28 s</p>
    </div>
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
