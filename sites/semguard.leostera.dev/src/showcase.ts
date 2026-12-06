import sources from '../public/marks/sources.json';
import samples from '../public/measurements/agent-turns.json';
import { fieldRules, playgroundLanguages, type FieldRule } from './field-rules.ts';
import { highlightSnippet } from './client/highlight.ts';
import { esc } from './html.ts';

interface Snapshot {
  name: string;
  config: string;
  rules: number;
}
function snapshot(repo: string, rev: string, rules: number, name = repo): Snapshot {
  return { name, config: `https://github.com/leostera/${repo}/blob/${rev}/semguard.toml`, rules };
}

const snapshots: Record<string, Snapshot> = {
  'cargo-gc': snapshot('cargo-gc', '6b3a45442af59115b5317446a8ba00cec78e1d15', 230),
  'axo': snapshot('axo', 'be2fcb043bb9bf9889b13bf82faa6734a5b873dc', 224, 'Axo'),
  'git-twig': snapshot('git-twig', 'de9dfb4ee40041f1ea822f101e44504245d7a2d3', 208),
  'fatedb': snapshot('fatedb', '57ac03a97206ba8eed1e306580bdc710dee0f504', 162, 'FateDB'),
  'cloudcache': snapshot('cloudcache', 'd55204e720c19168ad4d3ee09217a9bb3606ff35', 99),
  'semguard': snapshot('semguard', '9060d8dc8b9560f18d87b274e6e5939641954bd3', 67),
  cinex: { name: 'Cinex', config: '/measurements/agent-turns.json', rules: samples.runs.find(r => r.n === 'cinex')!.rules },
};
const marks: Record<string, { file?: string; url: string }> = sources;
function logo(id: string, name: string, cls = '') {
  const asset = marks[id];
  return asset ? `<img class="${cls}" src="/marks/${asset.file ?? id + '.svg'}" alt="${esc(name)}" title="${esc(name)}" width="29" height="29">` : esc(name);
}

function card(rule: FieldRule) {
  const { lang, repo, entry, id, mark } = rule;
  const name = playgroundLanguages.find(l => l.id === lang)!.name;
  const code = rule.snippet ?? rule.files[entry]!.trimEnd();
  const i = code.indexOf(mark);
  const paint = (s: string) => s.split('\n').map(line => line && highlightSnippet(line, entry, lang)).join('\n');
  const sample = paint(code.slice(0,i)) + '<mark>' + paint(mark) + '</mark>' + paint(code.slice(i+mark.length));
  const config = snapshots[repo]!.config;
  const pack = rule.rule.includes('/');
  const source = pack ? `https://github.com/leostera/semguard/blob/v0.7/packs/${lang}/rules/${id}.dl` : new URL(`.semguard/rules/${id}.dl`, config).href;
  return `<article class="rule-card" data-rule="${rule.rule}">
    ${logo(lang, name, 'corner-lang')}
    <p class="card-kind">${repo} · ${pack ? 'enabled pack' : 'project rule'}</p>
    <h3>${esc(rule.title)}</h3>
    <figure><figcaption>${esc(entry)}</figcaption><pre><code class="sample">${sample}</code></pre></figure>
    <p class="advice">${esc(rule.blurb)}</p>
    <div class="card-link"><a href="/try?lang=${lang}&amp;example=${id}">Try the fix →</a> · <a href="${source}">Rule source</a></div>
  </article>`;
}

export function rulesSection() {
  return `<section class="showcase" id="rules" aria-labelledby="rule-head">
    <h2 id="rule-head">What do you want to catch?</h2>
    <p>Small, runnable examples of rules these projects use.</p>
    <div class="rule-grid" tabindex="0" role="region" aria-roledescription="carousel" aria-label="Rule examples">${fieldRules.map(card).join('')}</div>
    <div class="deal"><button id="back" aria-label="Scroll back">←</button><button id="forward" aria-label="Scroll forward">→</button></div>
  </section>`;
}

export function languagesSection() {
  const all = [...playgroundLanguages].sort((a,b) => a.name.localeCompare(b.name,'en'));
  const tile = ({id,name}: typeof all[number]) => `<a href="/try?lang=${id}" title="${esc(name)}">${logo(id,name)}</a>`;
  return `<section class="showcase" id="languages"><h2>Guardrails for any language</h2>
    <div class="logo-wall">${all.filter(l => marks[l.id]).map(tile).join('')}</div>
    <p class="also-langs">Also supported: ${all.filter(l => !marks[l.id]).map(tile).join(', ')}.</p></section>`;
}

function measurementCells(name: string) {
  if (name !== 'axo' && name !== 'cinex') return '<td colspan="4" class="unmeasured">Not measured</td>';
  const runs = samples.runs.filter(r => r.n === name);
  const median = (key: 'cold'|'warm'|'edit') => Math.round(runs.map(r => r[key]).sort((a,b) => a-b)[Math.floor(runs.length/2)]!);
  const project = samples.projects[name];
  return `<td>${project.loc.toLocaleString('en-US')}</td><td>${median('cold')} ms</td><td>${median('warm')} ms</td><td>${median('edit')} ms</td>`;
}

export function scaleSection() {
  const projects = Object.entries(snapshots).sort(([, a], [, b]) => b.rules - a.rules || a.name.localeCompare(b.name));
  const rows = projects.map(([repo, { name, config, rules }]) =>
    `<tr><th scope="row"><a href="${config}">${esc(name)}</a></th><td>${rules}</td>${measurementCells(repo)}</tr>`).join('');
  return `<section class="showcase" id="size"><h2>Guardrails for any size</h2>
    <p>Enabled rules per project, including both built-in packs and project rules.</p>
    <div class="scrollbench"><table class="latency"><thead><tr><th>Codebase</th><th>Enabled rules</th><th>LOC</th><th>Cold</th><th>Warm</th><th>One file changed</th></tr></thead>
    <tbody>${rows}</tbody></table></div>
    <p class="method">Axo and Cinex timings: median of seven alternating trials per project · Apple M1 Ultra · semguard 0.7.0</p>
    <details><summary>What we measured</summary>
    <p>Axo and Cinex each enabled 224 rules in six checked-in packs. LOC counts tracked Rust, Swift, C#, Python and JS/TS source, including tests and files excluded from checks.</p>
    <p>Cold started a new server with an empty semguard cache, not a cold OS. Warm repeated the unchanged check. The edit added a comparator-free sort to a TypeScript test and produced a new finding every time. Times include CLI startup and JSON output. <a href="/measurements/agent-turns.json">Snapshots and all 14 trials →</a></p></details>
    </section>`;
}
