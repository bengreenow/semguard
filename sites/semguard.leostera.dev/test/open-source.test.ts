import { expect, test } from 'bun:test';
import linux from '../public/measurements/linux-root.json';
import evidence from '../public/measurements/open-source.json';
import { scaleSection } from '../src/scale.ts';

test('published edit timings require a checked edit after an identical reused result', () => {
  const section = scaleSection();
  const table = section.split('</tbody>')[0]!;
  for (const p of evidence.pilots) {
    if (!p.verified || p.scope === 'kernel/') { expect(table).not.toContain(p.label); continue; }
    expect(table).toContain(p.label);
    const { cold, warm, edit } = p.trial;
    expect(cold?.answer).toBe('checked');
    expect(warm?.answer).toBe('reused');
    expect(warm?.findings_sha).toBe(cold?.findings_sha);
    expect(edit?.answer).toBe('checked');
    expect(edit?.target).toBe(cold!.target! + 1);
    expect(edit?.files?.computed).toBe(1);
  }
  expect(section).not.toContain('Full Linux repository:');
  expect(linux.verified).toBe(true);
  expect(linux.trial.warm.answer).toBe('reused');
  expect(linux.trial.warm.findings_sha).toBe(linux.trial.cold.findings_sha);
  expect(linux.trial.edit.files.computed).toBe(1);
  expect(linux.trial.edit.target).toBe(linux.trial.cold.target + 1);
  expect(table).toContain('Linux (full repository)');
  expect(section).not.toContain('<details>');
  expect(table).not.toContain('<small>');
  expect(section).toContain('<p class="method">Trials ran on an Apple M1 Ultra</p>');
});
