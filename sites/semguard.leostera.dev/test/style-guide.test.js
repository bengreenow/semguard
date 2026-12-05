import { expect, test } from 'bun:test';
import { PLAYGROUND_LANGUAGES } from '../public/playground-examples.js';
import { loadSemguardWasm } from '../public/wasi-vfs.js';
import { onboarding } from '../src/onboarding.ts';

test('the published style-guide example catches checkout, allows config, and clears after the fix', async () => {
  const example = PLAYGROUND_LANGUAGES.find(lang => lang.id === 'rust').examples.find(ex => ex.id === 'style-guide');
  const readme = await Bun.file(new URL('../../../README.md', import.meta.url)).text();
  const rulePath = '.semguard/rules/env-chokepoint.dl';
  for (const doc of [readme, onboarding]) {
    expect(doc).toContain('/try?lang=rust&example=style-guide');
    expect(doc).toContain(example.files[rulePath].trim());
  }

  const bundle = await Bun.file(new URL('../public/wasm/core.wasm.gz', import.meta.url)).bytes();
  const checker = await loadSemguardWasm(Bun.gunzipSync(bundle));
  const before = checker.check(example.files);
  expect(before.violations.map(({ rule, file, line }) => [rule, file, line]))
    .toEqual([['env-chokepoint', 'src/checkout.rs', 2]]);
  expect(before.passed).toBe(false);

  const fixed = example.files['src/checkout.rs'].replace('std::env::var("PORT").ok()', 'crate::config::port()');
  const after = checker.check({ ...example.files, 'src/checkout.rs': fixed });
  expect(after).toMatchObject({ ok: true, passed: true, violations: [] });
});
