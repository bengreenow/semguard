import { expect, test } from 'bun:test';
import { loadSemguardWasm } from '../public/wasi-vfs.js';
import { BUNDLE_FOR_LANG } from '../public/playground-examples.js';

test('the playground checks Wrangler JSONC with the same rule as the CLI', async () => {
  const bundle = new URL(`../public/wasm/${BUNDLE_FOR_LANG.json}.wasm.gz`, import.meta.url);
  const checker = await loadSemguardWasm(Bun.gunzipSync(await Bun.file(bundle).bytes()));
  const rule = new URL('../../../crates/semguard/tests/fixtures/preview-endpoints.dl', import.meta.url);
  const files = {
    'semguard.toml': '[project]\nlanguages = ["json"]\n',
    '.semguard/rules/preview-endpoints.dl': await Bun.file(rule).text(),
    'wrangler.jsonc': '{\n// No preview URLs.\n"workers_dev": false, "preview_urls": true,\n}',
  };
  expect(checker.check(files)).toMatchObject({
    ok: true, passed: false,
    violations: [{rule: 'preview-endpoints', file: 'wrangler.jsonc', bindings: expect.arrayContaining([['Key', 'preview_urls']])}],
  });
  files['wrangler.jsonc'] = files['wrangler.jsonc'].replace('true', 'false');
  expect(checker.check(files)).toMatchObject({ ok: true, passed: true, violations: [] });
});
