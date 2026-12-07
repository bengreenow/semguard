import { expect, test } from 'bun:test';
import { agentIndex } from '../src/agent-index.ts';
import { landing } from '../src/landing.ts';
import rubrics from '../src/rubrics.json';

test('the agent index follows the homepage sections and every runnable rubric', () => {
  const index = agentIndex();
  const page = landing();
  for (const section of ['rules', 'rubrics', 'languages', 'size', 'voices', 'ready']) {
    expect(page).toContain(`id="${section}"`);
    expect(index).toContain(`https://semguard.leostera.dev/#${section}`);
  }
  for (const { label, lang, id } of rubrics) {
    expect(index).toContain(`[${label}](https://semguard.leostera.dev/try?lang=${lang}&example=${id})`);
  }
});
