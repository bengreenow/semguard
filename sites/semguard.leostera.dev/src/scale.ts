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
    if (!p.verified || !cold?.files || !warm || !edit) return [];
    const key = p.scope === 'kernel/' ? 'linux-subtree' : p.project.split('/')[1]!;
    if (!Object.hasOwn(lines.projects, key)) throw new Error('Missing LOC for ' + p.project);
    return [{
      loc: lines.projects[key as keyof typeof lines.projects].loc, name: p.label,
      source: `https://github.com/${p.project}/tree/${p.revision}`,
      rules: cold.rules!, files: cold.files.total,
      cold: cold.wall_ms!, warm: warm.wall_ms, edit: edit.wall_ms,
    }];
  });
}

function time(ms: number) { return ms < 1000 ? `${ms} ms` : `${(ms/1000).toFixed(2)} s`; }
function render(row: Row) {
  return `<tr><th scope="row"><a href="${row.source}">${row.name}</a></th><td>${row.rules}</td><td>${row.loc.toLocaleString('en-US')}</td><td>${row.files.toLocaleString('en-US')}</td><td>${time(row.cold)}</td><td>${time(row.warm)}</td><td>${time(row.edit)}</td></tr>`;
}

export function scaleSection() {
  const rows = [...(Object.keys(projects.projects) as Project[]).map(configured), ...completedPilots()]
    .sort((a,b) => b.rules - a.rules || a.name.localeCompare(b.name));
  return `<section class="showcase" id="size"><h2 id="open-source">Guardrails for any size</h2>
    <p>How long does a check take after your agent changes one file?</p>
    <div class="scrollbench"><table class="latency"><thead><tr><th>Codebase</th><th>Enabled rules</th><th>LOC</th><th>Files checked</th><th>Cold</th><th>Warm</th><th>One file changed</th></tr></thead>
    <tbody>${rows.map(render).join('')}</tbody></table></div>
    <p class="method">Apple M1 Ultra · semguard 0.7.0 · Kubernetes, PyTorch and Linux are single trials; other rows show seven-run medians.</p>
    <p><strong>Full Linux repository:</strong> a native build with Datafox 0.6.0 checked ${linux.files.total.toLocaleString('en-US')} files in a ${lines.projects.linux.loc.toLocaleString('en-US')}-LOC checkout. One cold, in-process run took <strong>${(linux.wall_ms / 1000).toFixed(1)} s</strong> with ${linux.rules} rules, ${linux.findings.toLocaleString('en-US')} findings and ${(linux.peak_kib / 1024 ** 2).toFixed(1)} GiB sampled peak memory. No full-tree warm or edit timing.</p>
    <details><summary>What we measured</summary>
    <p>Cold starts a new server with an empty semguard cache, not a cold OS. Warm repeats the check unchanged. Each timed edit produced a new finding in the changed file. Times include CLI startup and JSON output; fetching source is never timed.</p>
    <p>Files checked is semguard’s reported file count. LOC counts physical lines in source files in the measured snapshot or subtree, including comments, blanks, tests and vendored sources, not just the files semguard checked. All rows use the <a href="/measurements/source-lines.json">same extension list and counting method</a>. Enabled rules include both packs and project rules.</p>
    <p>Fresh installs are our experiments, not upstream configurations. Kubernetes used Go and structure. PyTorch’s detected packs included Python but not C++. We explicitly enabled C for Linux. The Linux table row covers only <code>kernel/</code>. The full-tree run used an empty cache and no daemon: on an earlier attempt the daemon finished, but its result exceeded the CLI’s 256 MiB message limit. See the <a href="/measurements/linux-root.json">full-tree measurement</a> for the configuration, counts and stage timings. VS Code was not timed because the source download returned HTTP 429.</p>
    <p><a href="/measurements/agent-turns.json">Project snapshots and all 49 trials</a> · <a href="/measurements/open-source.json">Fresh-install snapshots and results</a></p></details></section>`;
}
