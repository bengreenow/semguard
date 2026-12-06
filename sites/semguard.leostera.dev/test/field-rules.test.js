import { expect, test } from 'bun:test';
import { fieldRules, playgroundLanguages } from '../src/field-rules.ts';
import { BUNDLE_FOR_LANG } from '../public/playground-examples.js';
import { loadSemguardWasm } from '../public/wasi-vfs.js';

const bundles = new Map();
for (const rule of fieldRules) {
  test(`homepage opens a runnable ${rule.rule} violation`, async () => {
    const language = playgroundLanguages.find(l => l.id === rule.lang);
    const [example] = language.examples.filter(e => e.id === rule.id);
    expect(example).toBe(rule);
    expect(example.files[example.entry]).toContain(rule.snippet ?? rule.mark);
    const bundle = BUNDLE_FOR_LANG[language.id];
    if (!bundles.has(bundle)) {
      const bytes = await Bun.file(new URL(`../public/wasm/${bundle}.wasm.gz`, import.meta.url)).bytes();
      bundles.set(bundle, await loadSemguardWasm(Bun.gunzipSync(bytes)));
    }
    const result = bundles.get(bundle).check(example.files);
    expect(result.ok).toBe(true);
    expect(result.violations.map(v => v.rule)).toContain(rule.rule);
  });
}
