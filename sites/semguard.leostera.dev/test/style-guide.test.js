import { expect, test } from 'bun:test';
import { PLAYGROUND_LANGUAGES } from '../public/playground-examples.js';
import { loadSemguardWasm } from '../public/wasi-vfs.js';
import { onboarding } from '../src/onboarding.ts';

async function loadChecker() {
  const bundle = await Bun.file(new URL('../public/wasm/core.wasm.gz', import.meta.url)).bytes();
  return loadSemguardWasm(Bun.gunzipSync(bundle));
}

test('the published style-guide example catches checkout, allows config, and clears after the fix', async () => {
  const example = PLAYGROUND_LANGUAGES.find(lang => lang.id === 'rust').examples.find(ex => ex.id === 'style-guide');
  const readme = await Bun.file(new URL('../../../README.md', import.meta.url)).text();
  const rulePath = '.semguard/rules/env-chokepoint.dl';
  for (const doc of [readme, onboarding]) {
    expect(doc).toContain('/try?lang=rust&example=style-guide');
    expect(doc).toContain(example.files[rulePath].trim());
  }

  const checker = await loadChecker();
  const before = checker.check(example.files);
  expect(before.violations.map(({ rule, file, line }) => [rule, file, line]))
    .toEqual([['env-chokepoint', 'src/checkout.rs', 2]]);
  expect(before.passed).toBe(false);

  const fixed = example.files['src/checkout.rs'].replace('std::env::var("PORT").ok()', 'crate::config::port()');
  const after = checker.check({ ...example.files, 'src/checkout.rs': fixed });
  expect(after).toMatchObject({ ok: true, passed: true, violations: [] });
});

test('the order guardrail flags the endpoint, names the allowed API, and accepts the fix', async () => {
  const example = PLAYGROUND_LANGUAGES.find(lang => lang.id === 'rust').examples.find(ex => ex.id === 'order-cancellation');
  const checker = await loadChecker();
  const before = checker.check(example.files);
  expect(before.passed).toBe(false);
  expect(before.violations).toHaveLength(1);
  expect(before.violations[0]).toMatchObject({
    rule: 'order-status', file: 'src/api.rs', line: 4, help: expect.stringContaining('orders::cancel'),
  });

  const fixed = example.files['src/api.rs'].replace('crate::store::set_status(current, Status::Cancelled)', 'crate::orders::cancel(current)');
  expect(checker.check({ ...example.files, 'src/api.rs': fixed })).toMatchObject({ ok: true, passed: true, violations: [] });
});
