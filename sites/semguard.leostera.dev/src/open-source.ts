import study from '../public/measurements/open-source.json';

interface Sample { wall_ms?: number; rules?: number; files?: { total: number }; stopped?: string }
interface Pilot {
  label: string;
  project: string;
  revision: string;
  verified: boolean;
  unavailable?: string;
  trial: { cold?: Sample; warm?: Sample; edit?: Sample };
}

function time(sample?: Sample) {
  const ms = sample?.wall_ms;
  if (ms === undefined) return '—';
  return ms < 1000 ? `${ms} ms` : `${(ms/1000).toFixed(2)} s`;
}

function row(pilot: Pilot) {
  const { cold, warm, edit } = pilot.trial;
  const source = `https://github.com/${pilot.project}/tree/${pilot.revision}`;
  const heading = `<th scope="row"><a href="${source}">${pilot.label}</a></th>`;
  if (pilot.unavailable) return `<tr>${heading}<td colspan="5">${pilot.unavailable}</td></tr>`;
  return `<tr>${heading}
    <td>${cold?.files?.total.toLocaleString('en-US') ?? '—'}</td><td>${cold?.rules ?? '—'}</td>
    <td>${cold?.stopped ?? time(cold)}</td><td>${time(warm)}</td><td>${pilot.verified ? time(edit) : '—'}</td></tr>`;
}

export function openSourceSection() {
  return `<section class="showcase" id="open-source"><h2>Trying semguard on large open-source projects</h2>
    <p>How long does a check take on a fresh install? We ran semguard on pinned source snapshots. These are our experiments, not upstream configurations.</p>
    <div class="scrollbench"><table class="latency"><thead><tr><th>Project</th><th>Files checked</th><th>Enabled rules</th><th>Cold</th><th>Warm</th><th>One file changed</th></tr></thead>
    <tbody>${study.pilots.map(row).join('')}</tbody></table></div>
    <p class="method">Single trials, not medians · Apple M1 Ultra · semguard 0.7.0</p>
    <details><summary>What the timings cover</summary>
    <p>Each cold check used an empty semguard cache and a new server, not a cold OS. Warm repeated the same check; the one-file edit had to produce a new finding at that file. Times include CLI startup and writing all findings as JSON. No existing findings were baselined.</p>
    <p>Files checked means files reported by semguard, not every file in the checkout. Kubernetes used the Go and structure packs. PyTorch’s auto-detected packs included Python but not C++. Linux’s init selected only structure, so we explicitly added C. Any separately labeled subtree is a different workload, not a whole-project timing. A dash means no verified measurement.</p>
    <p>No upstream guides were changed and no agent ablation was run. <a href="/measurements/open-source.json">Source revisions, pack lists and trial results →</a></p></details></section>`;
}
