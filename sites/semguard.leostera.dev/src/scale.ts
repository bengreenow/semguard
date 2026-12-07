import projects from '../public/measurements/agent-turns.json';
import pilots from '../public/measurements/open-source.json';

import linux from '../public/measurements/linux-root.json';
import lines from '../public/measurements/source-lines.json';

type Project = keyof typeof projects.projects;
const names: Partial<Record<Project, string>> = { axo: 'Axo', cinex: 'Cinex', fatedb: 'FateDB' };

interface Row {
  name: string; source: string;
  rules: number; files: number; loc: number;
  cold: number; warm: number; edit: number;
}

function configured(repo: Project): Row {
  const sample = projects.projects[repo];
  const runs = projects.runs.filter(r => r.n === repo);
  const median = (key: 'cold'|'warm'|'edit') => Math.round(runs.map(r => r[key]).sort((a,b) => a-b)[Math.floor(runs.length/2)]!);
  return {
    name: names[repo] ?? repo,
    source: repo === 'cinex' ? '/measurements/agent-turns.json' : `https://github.com/leostera/${repo}/blob/${sample.sha}/semguard.toml`,
    rules: runs[0]!.rules, files: runs[0]!.files.total, loc: lines.projects[repo].loc,
    cold: median('cold'), warm: median('warm'), edit: median('edit'),
  };
}

function completedPilots(): Row[] {
  return pilots.pilots.flatMap(p => {
    const { cold, warm, edit } = p.trial;
    if (p.scope === 'kernel/' || !p.verified || !cold?.files || !warm || !edit) return [];
    const key = p.project.split('/')[1]!;
    if (!Object.hasOwn(lines.projects, key)) throw new Error('Missing LOC for ' + p.project);
    return [{
      loc: lines.projects[key as keyof typeof lines.projects].loc, name: p.label,
      source: `https://github.com/${p.project}/tree/${p.revision}`,
      rules: cold.rules!, files: cold.files.total,
      cold: cold.wall_ms!, warm: warm.wall_ms, edit: edit.wall_ms,
    }];
  });
}

function fullLinux(): Row {
  const {cold, warm, edit} = linux.trial;
  return {
    name: 'Linux (full repository)', source: '/measurements/linux-root.json',
    loc: lines.projects.linux.loc, files: cold.files.total, rules: cold.rules,
    cold: cold.wall_ms, warm: warm.wall_ms, edit: edit.wall_ms,
  };
}

function time(ms: number) { return ms < 1000 ? `${ms} ms` : `${(ms/1000).toFixed(2)} s`; }
function render(row: Row) {
  return `<tr><th scope="row"><a href="${row.source}">${row.name}</a></th><td>${row.rules}</td><td>${row.loc.toLocaleString('en-US')}</td><td>${row.files.toLocaleString('en-US')}</td><td>${time(row.cold)}</td><td>${time(row.warm)}</td><td>${time(row.edit)}</td></tr>`;
}

export function scaleSection() {
  const rows = [...(Object.keys(projects.projects) as Project[]).map(configured), ...completedPilots(), fullLinux()]
    .sort((a,b) => b.loc - a.loc || a.name.localeCompare(b.name));
  return `<section class="showcase" id="size"><h2 id="open-source">Guardrails for any size</h2>
    <p>How long does a check take after your agent changes one file?</p>
    <div class="scrollbench"><table class="latency"><thead><tr><th>Codebase</th><th>Enabled rules</th><th aria-sort="descending">LOC</th><th>Files checked</th><th>Cold</th><th>Warm</th><th>One file changed</th></tr></thead>
    <tbody>${rows.map(render).join('')}</tbody></table></div>
    <p class="method">Trials ran on an Apple M1 Ultra</p>
    </section>`;
}
