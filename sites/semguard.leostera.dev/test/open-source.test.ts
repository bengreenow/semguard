import { expect, test } from 'bun:test';
import evidence from '../public/measurements/open-source.json';
import { openSourceSection } from '../src/open-source.ts';

test('published edit timings require a checked edit after an identical reused result', () => {
  const section = openSourceSection();
  for (const p of evidence.pilots) {
    expect(section).toContain(p.label);
    if (!p.verified) continue;
    const { cold, warm, edit } = p.trial;
    expect(cold?.answer).toBe('checked');
    expect(warm?.answer).toBe('reused');
    expect(warm?.findings_sha).toBe(cold?.findings_sha);
    expect(edit?.answer).toBe('checked');
    expect(edit?.target).toBe(cold!.target! + 1);
    expect(edit?.files?.computed).toBe(1);
  }
  expect(section).toContain('not upstream configurations');
  expect(section).toContain('Single trials, not medians');
});
