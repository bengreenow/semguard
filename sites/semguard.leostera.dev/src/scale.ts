import projects from '../public/measurements/agent-turns.json';
import pilots from '../public/measurements/open-source.json';

type Project = keyof typeof projects.projects;
const names: Partial<Record<Project, string>> = { axo: 'Axo', cinex: 'Cinex', fatedb: 'FateDB' };

interface Row {
  name: string; source: string; note: string;
  rules: number; files: number; loc?: number;
  cold: number; warm: number; edit: number;
}

function configured(repo: Project): Row {
  const sample = projects.projects[repo];
  const runs = projects.runs.filter(r => r.n === repo);
  const median = (key: 'cold'|'warm'|'edit') => Math.round(runs.map(r => r[key]).sort((a,b) => a-b)[Math.floor(runs.length/2)]!);
  return {
    name: names[repo] ?? repo, note: 'Project config · 7 runs',
    source: repo === 'cinex' ? '/measurements/agent-turns.json' : `https://github.com/leostera/${repo}/blob/${sample.sha}/semguard.toml`,
    rules: runs[0]!.rules, files: runs[0]!.files.total, loc: sample.loc,
    cold: median('cold'), warm: median('warm'), edit: median('edit'),
  };
}

function completedPilots(): Row[] {
  return pilots.pilots.flatMap(p => {
    const { cold, warm, edit } = p.trial;
    if (!p.verified || !cold?.files || !warm || !edit) return [];
    return [{
      name: p.label, note: 'Fresh install · 1 run',
      source: `https://github.com/${p.project}/tree/${p.revision}`,
      rules: cold.rules!, files: cold.files.total,
      cold: cold.wall_ms!, warm: warm.wall_ms, edit: edit.wall_ms,
    }];
  });
}

function time(ms: number) { return ms < 1000 ? `${ms} ms` : `${(ms/1000).toFixed(2)} s`; }
function render(row: Row) {
  const loc = row.loc === undefined ? '' : `<small>${row.loc.toLocaleString('en-US')} LOC</small>`;
  return `<tr><th scope="row"><a href="${row.source}">${row.name}</a><small>${row.note}</small></th><td>${row.rules}</td><td>${row.files.toLocaleString('en-US')}${loc}</td><td>${time(row.cold)}</td><td>${time(row.warm)}</td><td>${time(row.edit)}</td></tr>`;
}

export function scaleSection() {
  const rows = [...(Object.keys(projects.projects) as Project[]).map(configured), ...completedPilots()]
    .sort((a,b) => b.rules - a.rules || a.name.localeCompare(b.name));
  return `<section class="showcase" id="size"><h2 id="open-source">Guardrails for any size</h2>
    <p>How long does a check take after your agent changes one file?</p>
    <div class="scrollbench"><table class="latency"><thead><tr><th>Codebase</th><th>Enabled rules</th><th>Files checked</th><th>Cold</th><th>Warm</th><th>One file changed</th></tr></thead>
    <tbody>${rows.map(render).join('')}</tbody></table></div>
    <p class="method">Apple M1 Ultra · semguard 0.7.0 · project configurations show seven-run medians; fresh installs show single trials.</p>
    <details><summary>What we measured</summary>
    <p>Cold starts a new server with an empty semguard cache, not a cold OS. Warm repeats the check unchanged. Each timed edit produced a new finding in the changed file. Times include CLI startup and JSON output; fetching source is never timed.</p>
    <p>Files checked is semguard’s reported file count. Where shown, LOC counts tracked Rust, Swift, C#, Python and JS/TS lines, including tests and files excluded from checks. Enabled rules include both packs and project rules.</p>
    <p>Fresh installs are our experiments, not upstream configurations. Kubernetes used Go and structure. PyTorch’s detected packs included Python but not C++. We explicitly enabled C for Linux. Only its <code>kernel/</code> subtree completed: we stopped the full-tree cold check when a semguard process exceeded our benchmark’s 24 GiB memory cap. VS Code was not timed because the source download returned HTTP 429.</p>
    <p><a href="/measurements/agent-turns.json">Project snapshots and all 49 trials</a> · <a href="/measurements/open-source.json">Fresh-install snapshots and results</a></p></details></section>`;
}
