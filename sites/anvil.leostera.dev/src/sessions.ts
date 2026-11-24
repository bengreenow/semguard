/**
 * What the page shows, each exactly as it was: a rule, and what anvil (905fc8b) and pi-anvil
 * printed for a small crate, `app`, with that rule and two more. `main` reads `API_TOKEN` in
 * `server` and has `domain` call `http`; one branch adds a caller of `legacy`, another has an
 * agent read `CURRENCY` in `http`.
 */
import { esc } from './html.ts';

export interface Session {
  id: string;
  /** What the window's title bar says. */
  title: string;
  /** Read as a terminal or as a file in an editor. */
  look: 'terminal' | 'editor';
  /** The legend's line: what it shows, then what that is. */
  name: string;
  caption: string;
  text: string;
}

export const SESSIONS: Session[] = [
  {
    id: 'check',
    title: 'anvil check',
    look: 'terminal',
    name: 'anvil check',
    caption: 'reports every answer to a rule as a violation: where it is, and what it is about.',
    text: `$ anvil check
error[env-chokepoint]: Only \`config\` reads environment variables.
  --> src/server.rs:5
   = From: app::server::start, To: std::env::var

error[layers]: Nothing refers to a layer above its own.
  --> src/domain.rs:7
   = From: app::domain::Order::render, To: app::http::html, A: 2, B: 3

2 violations (2 errors, 0 warnings) from 2 rules, in 1ms.
Not run without --base: no-new-legacy.`,
  },
  {
    id: 'rule',
    title: '.anvil/rules/env-chokepoint.dl',
    look: 'editor',
    name: 'A rule',
    caption: 'is a Datalog query over the program’s graph. Its comment says what must hold, and why.',
    text: `% Only \`config\` reads environment variables.
%
% One place knows every setting and its default.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")`,
  },
  {
    id: 'base',
    title: 'anvil check --base main',
    look: 'terminal',
    name: '--base main',
    caption: 'fails only on what main didn’t have. Rules can ask about it too: no new callers of legacy.',
    text: `$ anvil check --base main
error[no-new-legacy]: No new callers of \`legacy\`: it's being replaced.
  --> src/http.rs:13
   = From: app::http::receipt, To: app::legacy::total

1 new violation (1 error, 0 warnings) from 3 rules, in 35ms.
Not shown: 2 violations in main (9593fbc737d4).`,
  },
  {
    id: 'pi',
    title: 'pi',
    look: 'terminal',
    name: 'pi-anvil',
    caption: 'hands the agent what its turn broke, and why the rule exists, before it stops.',
    text: `anvil check: this run introduced 1 violation of the project's rules. Fix them before you finish. If a rule is wrong for this change, say so instead of working around it.

error[env-chokepoint]: Only \`config\` reads environment variables.
  --> src/http.rs:9
   = From: app::http::html, To: std::env::var

Why these rules exist:

env-chokepoint (.anvil/rules/env-chokepoint.dl): Only \`config\` reads environment variables.
One place knows every setting and its default.`,
  },
];

/** A session's text as HTML, with what anvil prints set apart: errors, sites, bindings. */
export function paint(text: string): string {
  return text
    .split('\n')
    .map((line) => {
      const escaped = esc(line);
      if (line.startsWith('%')) return `<span class="c">${escaped}</span>`;
      if (line.startsWith('$ ')) return `<span class="p">$</span> ${esc(line.slice(2))}`;
      const error = /^(error|warning)\[([^\]]+)\](.*)$/.exec(line);
      if (error)
        return `<span class="${error[1] === 'error' ? 'e' : 'w'}">${error[1]}[${esc(error[2]!)}]</span><b>${esc(error[3]!)}</b>`;
      if (/^\s+(-->|=) /.test(line)) return `<span class="d">${escaped}</span>`;
      return escaped.replace(/&quot;[^&]*&quot;/g, (s) => `<span class="s">${s}</span>`);
    })
    .join('\n');
}
