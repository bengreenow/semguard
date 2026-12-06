import { expect, test } from 'bun:test';
import evidence from '../public/measurements/open-source.json';
import { scaleSection } from '../src/scale.ts';

test('published edit timings require a checked edit after an identical reused result', () => {
  const section = scaleSection();
  const table = section.split('</tbody>')[0]!;
  for (const p of evidence.pilots) {
    if (!p.verified) { expect(table).not.toContain(p.label); continue; }
    expect(table).toContain(p.label);
    const { cold, warm, edit } = p.trial;
    expect(cold?.answer).toBe('checked');
    expect(warm?.answer).toBe('reused');
    expect(warm?.findings_sha).toBe(cold?.findings_sha);
    expect(edit?.answer).toBe('checked');
    expect(edit?.target).toBe(cold!.target! + 1);
    expect(edit?.files?.computed).toBe(1);
  }
  expect(section).toContain('not upstream configurations');
  for (const fact of ['455.7 s', '65,008', '39,228,507', '832,445', '27.3 GiB', 'No full-tree warm or edit timing']) {
    expect(section).toContain(fact);
    expect(table).not.toContain(fact);
  }
  expect(table).not.toContain('<small>');
  expect(section).toContain('single trials; other rows show seven-run medians');
});
