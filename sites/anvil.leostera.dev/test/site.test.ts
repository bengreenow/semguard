import { expect, test } from 'bun:test';
import { handle } from '../src/worker.ts';
import { paint, SESSIONS } from '../src/sessions.ts';

test('the page names anvil, shows every session, and onboards from llms.txt', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  expect(page).toContain('<h1 id="title">anvil</h1>');
  for (const session of SESSIONS) expect(page).toContain(`data-shot="${session.id}"`);
  expect(page).toContain('https://anvil.leostera.dev/llms.txt');
  expect(page).toContain('error[env-chokepoint]');
});

test('llms.txt tells an agent how to install, set up, write rules and keep checking', async () => {
  const text = await handle(new Request('https://x/llms.txt'))!.text();
  for (const step of ['## Install', '## Set up', '## Write the project', '## Keep checking', 'anvil init'])
    expect(text).toContain(step);
});

test('what the static assets serve is not a page, and pages are only read', async () => {
  expect(handle(new Request('https://x/site.css'))).toBeNull();
  expect(handle(new Request('https://x/', { method: 'POST' }))!.status).toBe(405);
  expect(await handle(new Request('https://x/', { method: 'HEAD' }))!.text()).toBe('');
});

test('a session is escaped, and what anvil prints is set apart', () => {
  expect(paint('$ anvil check')).toBe('<span class="p">$</span> anvil check');
  expect(paint('error[x]: <a>')).toBe('<span class="e">error[x]</span><b>: &lt;a&gt;</b>');
  expect(paint('  --> src/a.rs:1')).toBe('<span class="d">  --&gt; src/a.rs:1</span>');
  expect(paint('% why')).toBe('<span class="c">% why</span>');
  expect(paint('startsWith(To, "std")')).toBe('startsWith(To, <span class="s">&quot;std&quot;</span>)');
});
