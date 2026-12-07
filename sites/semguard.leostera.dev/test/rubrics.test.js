import { expect, test } from 'bun:test';
import rubrics from '../src/rubrics.json';
import fixes from './rubric-fixes.json';
import { playgroundLanguages } from '../src/field-rules.ts';
import { BUNDLE_FOR_LANG } from '../public/playground-examples.js';
import { loadSemguardWasm } from '../public/wasi-vfs.js';

import { landing } from '../src/landing.ts';

test('all 15 rubrics link to their examples between the cards and languages', () => {
  const page = landing();
  const section = page.split('id="rubrics"')[1].split('</section>')[0];
  expect(page.indexOf('id="rules"')).toBeLessThan(page.indexOf('id="rubrics"'));
  expect(page.indexOf('id="rubrics"')).toBeLessThan(page.indexOf('id="languages"'));
  expect(new Set(rubrics.map(r => r.label)).size).toBe(15);
  expect(section.match(/<th scope="row">/g)).toHaveLength(15);
  for (const {lang,id} of rubrics) expect(section).toContain(`href="/try?lang=${lang}&amp;example=${id}"`);
});

const bundles = new Map();
for (const {label, lang, id, rule} of rubrics) {
  test(`rubric: ${label} fires and clears in the playground`, async () => {
    const matches = playgroundLanguages.find(l => l.id === lang).examples.filter(e => e.id === id);
    expect(matches).toHaveLength(1);
    const {files, entry} = matches[0];
    const bundle = BUNDLE_FOR_LANG[lang];
    if (!bundles.has(bundle)) {
      const bytes = await Bun.file(new URL(`../public/wasm/${bundle}.wasm.gz`, import.meta.url)).bytes();
      bundles.set(bundle, await loadSemguardWasm(Bun.gunzipSync(bytes)));
    }
    const check = project => {
      const report = bundles.get(bundle).check(project);
      expect(report.ok, report.error).toBe(true);
      return report.violations.filter(v => v.rule === rule);
    };
    expect(check(files).length).toBeGreaterThan(0);
    const {from,to} = fixes[id];
    expect(files[entry]).toContain(from);
    expect(check({...files, [entry]: files[entry].replaceAll(from,to)})).toHaveLength(0);
  });
}
