# Measures a pack against its incumbents on real projects at pinned revisions (RFD0016):
#
#   python3 bench/incumbents/measure.py <make|toml|json> [--semguard PATH] [--cache DIR]
#                                       [--runs N] [--only ID]... [--out FILE]
#
# For each of the language's projects, it:
#
#   1. checks the project out at its revision under the cache directory (default
#      ~/.cache/semguard-rfd16; /tmp doesn't survive a restart);
#   2. writes a semguard.toml that reads the language's files alone, with the pack's off rules
#      turned on, so each one is measured;
#   3. runs semguard, then each incumbent as the project runs it: its own configuration and
#      directives, given the files semguard reads (`<lang>:file`);
#   4. times both, by wall clock and by CPU time. semguard checks files on every core, so on a
#      machine doing other work its wall clock grows and its CPU time doesn't;
#   5. compares their findings by file and line with compare.py and the incumbent's map.
#
# It writes bench/results/<date>-<lang>-<tools>.json, with the commands, the versions, the
# machine and its load.
import argparse, json, os, platform, re, resource, shutil, statistics, subprocess, sys, time

BENCH = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(BENCH))


def toml_text(pack, warn, exclude=()):
    # Only the language's files, as the incumbent reads: the project's other languages would
    # be read for rules over its graph, and the pack has none.
    excluded = ', '.join(f'"{f}"' for f in ('semguard.toml', *exclude))
    lines = ['[project]', f'languages = ["{pack}"]',
             '[rules]', f'packs = ["{pack}"]', 'warn = [' + ', '.join(f'"{pack}/{r}"' for r in warn) + ']',
             '[files]', f'exclude = [{excluded}]']
    return '\n'.join(lines) + '\n'


def taplo_config(root):
    # taplo reads a project's `.taplo.toml` or `taplo.toml`, and fetches schemas for the files
    # it knows (Cargo.toml, pyproject.toml): that's a check of which keys a tool reads, not of
    # what's written twice, and it needs the network.
    found = next((n for n in ('.taplo.toml', 'taplo.toml') if os.path.exists(os.path.join(root, n))), None)
    return '' if found else '--no-auto-config '


SPECS = {
    'make': {
        'language': 'Makefile',
        'off': ['no-eval-call', 'no-shell-call', 'comment-ai-vocabulary', 'comment-em-dash'],
        'corpora': [
            {'id': 'git', 'repo': 'git/git', 'rev': '566b6997dd4710b625c0882cf10a7443bf52d183'},
            {'id': 'postgres', 'repo': 'postgres/postgres', 'rev': '7f81519ec3fc88ee650ddeb6344cba10327ad71b'},
            {'id': 'redis', 'repo': 'redis/redis', 'rev': 'd2fba1fcbbc67741908efcb92d541e6ee86cc5ed'},
            {'id': 'prometheus', 'repo': 'prometheus/prometheus', 'rev': 'd6f5062df63d56672cd1657d1635210b37e58d94'},
        ],
        'tools': [
            {'tool': 'checkmake', 'version': 'checkmake --version', 'map': 'make-checkmake.txt', 'runs': 5,
             'command': lambda c, root, files: f'xargs -0 checkmake -o json < {files}',
             'shown': 'checkmake -o json <the files semguard reads>'},
        ],
    },
    'toml': {
        'language': 'TOML',
        'off': ['no-deep-inline-table', 'unpinned-build-backend', 'comment-ai-vocabulary', 'comment-em-dash'],
        'corpora': [
            {'id': 'cargo', 'repo': 'rust-lang/cargo', 'rev': '6689a7ea0f0ec976dafd608b3ed1628b9fc04200',
             'workspace': '.'},
            {'id': 'codex', 'repo': 'openai/codex', 'rev': '75df5098a6d92b40dc61e7a9964233ce9c359677',
             'workspace': 'codex-rs'},
            {'id': 'uv', 'repo': 'astral-sh/uv', 'rev': '68d13fb9d6529197074916a830f1942c99c94337', 'workspace': '.'},
            {'id': 'toml-test', 'repo': 'toml-lang/toml-test', 'rev': '96fd088448ec0f4d9f061c730ed7854399c46faf'},
        ],
        'tools': [
            {'tool': 'taplo', 'version': 'taplo --version', 'map': 'toml-taplo.txt', 'runs': 5,
             'command': lambda c, root, files: f'RUST_LOG=warn xargs -0 taplo lint --no-schema {taplo_config(root)}--colors never < {files} 2>&1',
             'shown': 'taplo lint --no-schema [--no-auto-config, without a taplo.toml] <the files semguard reads>'},
            # As the project runs it, with its deny.toml; and with the check that's the rule's
            # denied, since a project's deny.toml may allow `*` (codex's does).
            {'tool': 'cargo-deny', 'version': 'cargo deny --version', 'map': 'toml-cargo-deny.txt', 'runs': 3,
             'only': lambda c: 'workspace' in c,
             # cargo-deny reads `cargo metadata`, which downloads every crate's manifest once.
             'prepare': lambda c, root: f'cd {c["workspace"]} && cargo metadata --format-version 1 > /dev/null',
             'command': lambda c, root, files: f'cd {c["workspace"]} && cargo deny --format json --offline check bans 2>&1',
             'shown': 'cargo deny --format json --offline check bans (at the workspace, with its deny.toml)'},
            {'tool': 'cargo-deny-wildcards', 'reader': 'cargo-deny', 'version': 'cargo deny --version',
             'map': 'toml-cargo-deny.txt', 'runs': 3, 'only': lambda c: 'workspace' in c,
             'command': lambda c, root, files: f'cd {c["workspace"]} && cargo deny --format json --offline --config {wildcards(root, c)} check bans 2>&1',
             'shown': 'the same, its deny.toml with `[bans] wildcards = "deny"` and `allow-wildcard-paths = true`'},
        ],
    },
    'json': {
        'language': 'JSON',
        'off': ['no-deep-nesting', 'no-http-url'],
        'corpora': [
            {'id': 'json-schema-test-suite', 'repo': 'json-schema-org/JSON-Schema-Test-Suite',
             'rev': 'e2a68a15cd490750fd6b95e604e4054d7d978d1f'},
            {'id': 'vscode', 'repo': 'microsoft/vscode', 'rev': '911bb1f43ff2145fe9e660ea2f9f5c746674de81',
             'sparse': ['/**/*.json', '/**/*.jsonc', '/biome.json*']},
            {'id': 'rocket.chat', 'repo': 'RocketChat/Rocket.Chat', 'rev': '9211f6ccd3654ec5e7886f19055aec05bde99585',
             'sparse': ['/**/*.json', '/**/*.jsonc', '/biome.json*']},
            {'id': 'grafana', 'repo': 'grafana/grafana', 'rev': '124810818379edfe774b626e0f5bd0a107988355',
             'sparse': ['/**/*.json', '/**/*.jsonc', '/biome.json*']},
        ],
        'tools': [
            {'tool': 'biome', 'version': 'biome --version', 'map': 'json-biome.txt', 'runs': 5,
             'command': lambda c, root, files: f'xargs -0 biome lint --reporter=json --max-diagnostics=none {biome_config(root, c)} < {files} 2>/dev/null',
             'shown': 'biome lint --reporter=json --max-diagnostics=none <the files semguard reads>, with the '
                      "project's biome.json, or one that reads comments and trailing commas (JSONC) and files of any size"},
        ],
    },
}


def biome_config(root, c):
    # A project that runs Biome says how in its biome.json. One that doesn't is read as it's
    # written: VS Code's JSON files are JSONC (comments, trailing commas), and a few are over
    # Biome's 1 MiB. Biome applies a configuration only to the files under its directory, so
    # it's written at the project's root, and semguard.toml leaves it out.
    tracked = sh(['git', 'ls-files', 'biome.json', 'biome.jsonc'], root).strip()
    if not tracked:
        json.dump({'json': {'parser': {'allowComments': True, 'allowTrailingCommas': True}},
                   'files': {'maxSize': 64 * 1024 * 1024}}, open(os.path.join(root, 'biome.json'), 'w'), indent=2)
    return ''


def wildcards(root, c):
    # The project's deny.toml, with the wildcard check on: `*` denied, and a path dependency of
    # a crate that's never published allowed, as the rule does.
    ws = os.path.join(root, c['workspace'])
    src = next((os.path.join(ws, n) for n in ('deny.toml', '.deny.toml', '.cargo/deny.toml') if os.path.exists(os.path.join(ws, n))), None)
    text = open(src).read() if src else ''
    text = re.sub(r'(?m)^\s*(wildcards|allow-wildcard-paths)\s*=.*$', '', text)
    if re.search(r'(?m)^\[bans\]\s*$', text):
        text = re.sub(r'(?m)^\[bans\]\s*$', '[bans]\nwildcards = "deny"\nallow-wildcard-paths = true', text, count=1)
    else:
        text += '\n[bans]\nwildcards = "deny"\nallow-wildcard-paths = true\n'
    path = os.path.join(OUT, f'{c["id"]}.deny-wildcards.toml')
    open(path, 'w').write(text)
    return path


def sh(cmd, cwd=None, check=False):
    r = subprocess.run(cmd, cwd=cwd, shell=isinstance(cmd, str), capture_output=True, text=True)
    if check and r.returncode:
        sys.exit(f'{cmd}: {r.stderr}')
    return r.stdout


def checkout(c, root):
    if not os.path.isdir(os.path.join(root, '.git')):
        os.makedirs(root, exist_ok=True)
        sh(['git', 'init', '-q'], root, True)
        sh(['git', 'remote', 'add', 'origin', f'https://github.com/{c["repo"]}.git'], root, True)
        if c.get('sparse'):
            sh(['git', 'sparse-checkout', 'set', '--no-cone', *c['sparse']], root, True)
        rev = c['rev'] or 'HEAD'
        sh(['git', 'fetch', '-q', '--depth', '1', *(['--filter=blob:none'] if c.get('sparse') else []), 'origin', rev], root, True)
        sh(['git', 'checkout', '-q', 'FETCH_HEAD'], root, True)
    head = sh(['git', 'rev-parse', 'HEAD'], root).strip()
    if c['rev'] and head != c['rev']:
        sys.exit(f'{c["id"]}: at {head}, not {c["rev"]}')
    return head


def timed(cmd, cwd, runs):
    # Three runs first, untimed: macOS checks a binary it hasn't run before, a new build, for
    # its first runs (1.6 s, then 0.15 s, here).
    for _ in range(3):
        subprocess.run(cmd, cwd=cwd, shell=True, capture_output=True, text=True)
    samples, out = [], ''
    for _ in range(runs):
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        t = time.perf_counter()
        out = subprocess.run(cmd, cwd=cwd, shell=True, capture_output=True, text=True).stdout
        wall = (time.perf_counter() - t) * 1000
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        cpu = (after.ru_utime - before.ru_utime + after.ru_stime - before.ru_stime) * 1000
        samples.append((wall, cpu))
    return samples, out


def stat(samples):
    walls = [w for w, _ in samples]
    cpus = [c for _, c in samples]
    return {'samplesMs': [round(x, 1) for x in walls], 'medianMs': round(statistics.median(walls), 1),
            'cpuSamplesMs': [round(x, 1) for x in cpus], 'cpuMedianMs': round(statistics.median(cpus), 1)}


ap = argparse.ArgumentParser()
ap.add_argument('lang', choices=sorted(SPECS))
ap.add_argument('--semguard', default=os.path.join(REPO, 'target/release/semguard'))
ap.add_argument('--cache', default=os.path.expanduser('~/.cache/semguard-rfd16'))
ap.add_argument('--runs', type=int, default=None, help='timed runs of each tool (default: its own)')
ap.add_argument('--only', action='append', help='a corpus id to measure (default: all)')
ap.add_argument('--out', default=None)
args = ap.parse_args()
spec = SPECS[args.lang]
pack = args.lang
OUT = os.path.join(args.cache, 'out', pack)
os.makedirs(OUT, exist_ok=True)
S = os.path.abspath(args.semguard)

versions = {t['tool']: sh(t['version'] + ' 2>&1').strip().splitlines()[0] for t in spec['tools']}
results = []
for c in spec['corpora']:
    if args.only and c['id'] not in args.only:
        continue
    root = os.path.join(args.cache, pack, c['id'])
    rev = checkout(c, root)
    written = [] if pack != 'json' or sh(['git', 'ls-files', 'biome.json', 'biome.jsonc'], root).strip() else ['biome.json']
    open(os.path.join(root, 'semguard.toml'), 'w').write(toml_text(pack, spec['off'], written))
    answers = json.loads(sh([S, 'query', f'{pack}:file(F)', '--format', 'json', '--no-cache'], root) or '[]')
    files = sorted(a['F'] for a in answers)
    listed = os.path.join(OUT, f'{c["id"]}.files')
    open(listed, 'w').write(''.join(f + '\0' for f in files))
    loc = sum(open(os.path.join(root, f), errors='replace').read().count('\n') for f in files)
    runs = args.runs or 5
    sg, out = timed(f'{S} check --no-cache --format json', root, runs)
    semguard_json = os.path.join(OUT, f'{c["id"]}.semguard.json')
    open(semguard_json, 'w').write(out)
    incumbents = []
    for t in spec['tools']:
        if 'only' in t and not t['only'](c):
            continue
        if 'prepare' in t:
            sh(t['prepare'](c, root), root)
        samples, out = timed(t['command'](c, root, listed), root, args.runs or t['runs'])
        raw = os.path.join(OUT, f'{c["id"]}.{t["tool"]}.out')
        open(raw, 'w').write(out)
        cmp = os.path.join(OUT, f'{c["id"]}.{t["tool"]}.cmp')
        r = subprocess.run(['python3', os.path.join(BENCH, 'compare.py'), os.path.join(BENCH, t['map']), t.get('reader', t['tool']),
                            root, raw, semguard_json, '1000000', '--json', cmp + '.json'], capture_output=True, text=True)
        open(cmp + '.txt', 'w').write(r.stdout + r.stderr)
        if r.returncode:
            sys.exit(f'compare.py failed on {c["id"]} {t["tool"]}:\n{r.stderr}')
        incumbents.append({'tool': t['tool'], 'version': versions[t['tool']], 'command': t['shown'], **stat(samples),
                           'findings': json.load(open(cmp + '.json'))})
    result = {'id': c['id'], 'language': spec['language'], 'pack': pack, 'repo': c['repo'], 'rev': rev,
              'files': len(files), 'loc': loc,
              'semguard': {'command': 'semguard check --no-cache --format json', **stat(sg)},
              'incumbents': incumbents}
    results.append(result)
    print(c['id'], len(files), loc, (result['semguard']['medianMs'], result['semguard']['cpuMedianMs']),
          [(i['tool'], i['medianMs'], i['cpuMedianMs']) for i in incumbents], file=sys.stderr)

commit = sh(['git', '-C', REPO, 'rev-parse', 'HEAD']).strip()
dirty = sh(['git', '-C', REPO, 'status', '--porcelain', '--', 'crates', 'packs']).strip()
tools = '-'.join(dict.fromkeys(t['tool'].split('-wildcards')[0] for t in spec['tools']))
out = args.out or os.path.join(REPO, 'bench', 'results', f'{time.strftime("%Y-%m-%d")}-{pack}-{tools}.json')
json.dump({'schemaVersion': 1, 'generatedAt': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
           'semguardCommit': commit, 'semguardTree': 'clean' if not dirty else 'uncommitted',
           'protocol': 'findings-by-file-and-line',
           'machine': {'host': platform.node(), 'platform': sys.platform, 'arch': platform.machine(),
                       'cpu': sh('sysctl -n machdep.cpu.brand_string').strip(), 'cpus': os.cpu_count(),
                       'memoryBytes': int(sh('sysctl -n hw.memsize') or 0), 'loadAvg': list(os.getloadavg())},
           'results': results}, open(out, 'w'), indent=2)
print(out, file=sys.stderr)
