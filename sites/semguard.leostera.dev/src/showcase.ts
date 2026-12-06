import sources from '../public/marks/sources.json';
import samples from '../public/measurements/agent-turns.json';
import { fieldRules, playgroundLanguages, type FieldRule } from './field-rules.ts';
import { highlightSnippet } from './client/highlight.ts';
import { esc } from './html.ts';

type Project = keyof typeof samples.projects;
function snapshot(repo: Project) {
  return `https://github.com/leostera/${repo}/blob/${samples.projects[repo].sha}/`;
}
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
  const pack = rule.rule.includes('/');
  const source = pack ? `https://github.com/leostera/semguard/blob/v0.7/packs/${lang}/rules/${id}.dl` : new URL(`.semguard/rules/${id}.dl`, snapshot(repo as Project)).href;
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
