import { expect, test } from 'bun:test';
import { handle } from '../src/worker.ts';
import { paint, SESSIONS } from '../src/sessions.ts';
import { BENCHMARK } from '../src/benchmark.ts';
import { capabilityTable, speedTable, type Benchmark } from '../src/results.ts';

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

test('the page has both tables, from the benchmark, with where they came from', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  for (const row of BENCHMARK.capabilities) expect(page).toContain(row.check);
  for (const row of BENCHMARK.speed) expect(page).toContain(`<th scope="row">${row.target}<small>`);
  for (const tool of Object.values(BENCHMARK.tools)) expect(page).toContain(`>${tool}<small>`);
  expect(page).toContain(BENCHMARK.provenance.commits[0]!.slice(0, 7));
  expect(page).toContain('- uses: leostera/anvil@v0');
});

test('a cell says what it means to a screen reader, and a time reads as ms or s', () => {
  const b: Benchmark = {
    ...BENCHMARK,
    tools: { anvil: 'anvil', ruff: 'Ruff' },
    capabilities: [{ check: 'Cycles', example: '`a`', cells: { anvil: { cell: 'yes', how: 'a rule' }, ruff: { cell: 'no' } } }],
    speed: [{ target: 'httpx', language: 'python', files: 1234, warm: { anvil: 26, ruff: 15.6 }, cold: { anvil: 1340, ruff: 79 } }],
  };
  const caps = capabilityTable(b);
  expect(caps).toContain('<span class="sr">finds it</span><small>a rule</small>');
  expect(caps).toContain('<span class="sr">no rule for it</span>');
  expect(caps).toContain('<small><code>a</code></small>');
  const speed = speedTable(b);
  expect(speed).toContain('1,234');
  expect(speed).toContain('26 ms<small>1.34 s cold</small>');
  expect(speed).toContain('Ruff 16 ms<small>79 ms cold</small>');
});
