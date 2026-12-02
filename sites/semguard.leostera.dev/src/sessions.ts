/**
 * The steps of adopting a project rule: write a rule in Datalog, run `semguard check`,
 * baseline existing violations, and let your coding agent enforce it automatically.
 */
import { esc } from './html.ts';

export interface Session {
  id: string;
  /** What the window's title bar says. */
  title: string;
  /** Read as a terminal, a file in an editor, or live agent screenshots. */
  look: 'terminal' | 'editor' | 'agents';
  /** The legend's line: what it shows, then what that is. */
  name: string;
  caption: string;
  text: string;
}

export const SESSIONS: Session[] = [
  {
    id: 'rule',
    title: '.semguard/rules/env-chokepoint.dl',
    look: 'editor',
    name: 'Write a rule',
    caption: 'in a few lines of Datalog over the program graph. Its comment explains why it exists.',
    text: `% Only \`config\` reads environment variables.
%
% One place knows every setting and its default.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")`,
  },
  {
    id: 'check',
    title: 'semguard check',
    look: 'terminal',
    name: 'semguard check',
    caption: 'reports every violation across the whole project in milliseconds: where it is and why.',
    text: `$ semguard check
error[env-chokepoint]: Only \`config\` reads environment variables.
  --> src/server.rs:5
   = From: app::server::start, To: std::env::var

error[layers]: Nothing refers to a layer above its own.
  --> src/domain.rs:7
   = From: app::domain::Order::render, To: app::http::html, A: 2, B: 3

2 violations (2 errors, 0 warnings) from 2 rules, in 1ms.`,
  },
  {
    id: 'baseline',
    title: 'semguard baseline',
    look: 'terminal',
    name: 'semguard baseline',
    caption: 'accepts existing violations so new rules enforce cleanly from this commit forward.',
    text: `$ semguard baseline
2 violations accepted in .semguard/baseline.json.
$ semguard check
error[env-chokepoint]: Only \`config\` reads environment variables.
  --> src/http.rs:9
   = From: app::http::html, To: std::env::var

1 new violation (1 error, 0 warnings) from 2 rules, in 35ms.
Not shown: 2 baselined.`,
  },
  {
    id: 'agent',
    title: 'In your coding agent',
    look: 'agents',
    name: 'In your coding agent',
    caption: 'hooks into Codex, Claude Code, Pi, and OpenCode — catching new violations automatically before a turn ends.',
    text: '',
  },
];

/** A session's text as HTML, with what semguard prints set apart: errors, sites, bindings. */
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
