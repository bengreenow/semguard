# Compares a semguard pack's findings with an incumbent's on one project, by file and line
# (RFD0016):
#   python3 compare.py <map> <tool> <root> <incumbent.json> <semguard.json> [shown] [--json out.json]
#
# <map> is `<lang>-<tool>.txt`: each line a semguard rule, the incumbent's codes for the same
# check, optionally ` ~ ` and a regex a line must match for the incumbent's finding to count
# (ShellCheck's SC2086 is every unquoted expansion; a rule that reports it in one place is
# compared there), and optionally ` @ ` and a regex a file's path must match for either's
# finding to count (zizmor reads only workflows; the rule reads every file). <tool> says how
# to read <incumbent.json>:
#   shellcheck  `shellcheck -f json` (one array per batch xargs runs)
#   squawk      `squawk --reporter json` (one array per run; lines from 0)
#   sqlfluff    `sqlfluff lint --format json`
#   actionlint  `actionlint -format '{{json .}}'` (`untrusted-input` for its expression
#               check's untrusted values)
#   zizmor      `zizmor --format json`
#   yamllint    `yamllint -f parsable`
#   kube-linter `kube-linter lint --format json` (an object, not a line: each finding is put
#               on the line of the object that has it, `hostNetwork: true`, `image: nginx`)
#   checkmake   `checkmake -o json` (a target, not a line: phonydeclared and minphony are put
#               on the target's first rule, as the rule reports it; minphony's "is missing
#               from the Makefile" is `minphony-missing`)
#   taplo       `taplo lint` (its text: each error's message, `conflicting keys`, is its code)
#   biome       `biome lint --reporter=json`
#   cargo-deny  `cargo deny --format json check` (its diagnostics, on the manifest's line)
# <semguard.json> is `semguard check --no-cache --format json` at <root>, with a semguard.toml
# that turns the pack's off rules on, so each is measured.
import collections, json, os, re, subprocess, sys

args = [a for a in sys.argv[1:] if not a.startswith('--')]
out = sys.argv[sys.argv.index('--json') + 1] if '--json' in sys.argv else None
if out:
    args.remove(out)
mapping, tool, root, incumbent, semguard = args[:5]
shown = int(args[5]) if len(args) > 5 else 4


def rel(path):
    # Real paths: kube-linter names a file by its absolute path, and macOS's /tmp is
    # /private/tmp.
    return os.path.relpath(os.path.realpath(os.path.join(root, path)), os.path.realpath(root))


def line(f, n):
    try:
        return open(os.path.join(root, f), errors='replace').read().split('\n')[n - 1]
    except (OSError, IndexError):
        return ''


# The line of a Kubernetes object's document that a kube-linter check is about.
KUBE_KEYS = {
    'host-network': r'hostNetwork:\s*true',
    'host-pid': r'hostPID:\s*true',
    'host-ipc': r'hostIPC:\s*true',
    'privileged-container': r'privileged:\s*true',
    'privilege-escalation-container': r'(privileged|allowPrivilegeEscalation):\s*true',
}


def kube_line(x, nth):
    meta, obj = x['Object']['Metadata'], x['Object']['K8sObject']
    lines = open(meta['FilePath'], errors='replace').read().split('\n')
    starts = [0] + [i + 1 for i, l in enumerate(lines) if l.startswith('---')]
    ends = starts[1:] + [len(lines)]
    named = re.compile(rf'^\s*name:\s*["\']?{re.escape(obj["Name"])}["\']?\s*$')
    kind = re.compile(rf'^kind:\s*{obj["GroupVersionKind"]["Kind"]}\s*$')
    doc = next(((a, b) for a, b in zip(starts, ends)
                if any(kind.match(l) for l in lines[a:b]) and any(named.match(l) for l in lines[a:b])),
               (0, len(lines)))
    message = x['Diagnostic']['Message']
    image = re.search(r'container image, "([^"]*)"', message)
    if image:
        key = rf'image:\s*["\']?{re.escape(image.group(1))}["\']?\s*$'
    else:
        key = KUBE_KEYS.get(x['Check'], '^$')
    container = re.search(r'container "([^"]*)"', message)
    begin = doc[0]
    if container and not image:
        begin = next((i for i in range(*doc)
                      if re.match(rf'^\s*-?\s*name:\s*["\']?{re.escape(container.group(1))}', lines[i])), begin)
    # Two containers may run one image: the second report of it is on its second line.
    hits = [i for i in range(begin, doc[1]) if re.search(key, lines[i])] or [doc[0]]
    return hits[min(nth, len(hits) - 1)] + 1


def arrays(text):
    for batch in re.findall(r'^\[.*\]$', text, re.M):
        yield from json.loads(batch)


def documents(text):
    # One JSON document after another, each over many lines: xargs runs a tool more than once.
    decoder, i = json.JSONDecoder(), 0
    while True:
        while i < len(text) and text[i].isspace():
            i += 1
        if i >= len(text):
            return
        doc, i = decoder.raw_decode(text, i)
        yield doc


# A rule's targets, before its `:` or `::` (not `:=`), on a line that isn't a recipe's.
MAKE_RULE = re.compile(r'^([^:=#\t][^:=#]*?)\s*::?(?!=)')


def first_rule(f, target, n):
    # The first rule of a target in a Makefile: checkmake names a target, and reports
    # minphony on the file's last `.PHONY`.
    if not re.fullmatch(r'[\w.-]+', target):
        return n
    for i, l in enumerate(open(os.path.join(root, f), errors='replace').read().split('\n')):
        m = MAKE_RULE.match(l)
        if m and target in m.group(1).split():
            return i + 1
    return n


def findings():
    # A tool with nothing to report may print nothing.
    empty = {'kube-linter': '{"Reports": []}', 'biome': '{"diagnostics": []}', 'taplo': '', 'cargo-deny': ''}
    text = open(incumbent).read() or empty.get(tool, '[]')
    if tool == 'shellcheck':
        for x in arrays(text):
            yield f"SC{x['code']}", x['file'], x['line']
    elif tool == 'squawk':
        for x in arrays(text):
            yield x['rule_name'], x['file'], x['line'] + 1
    elif tool == 'sqlfluff':
        for f in json.loads(text):
            for v in f['violations']:
                yield v['code'], f['filepath'], v['start_line_no']
    elif tool == 'actionlint':
        for x in json.loads(text):
            # Its expression check names an untrusted value in its message.
            kind = 'untrusted-input' if 'potentially untrusted' in x['message'] else x['kind']
            yield kind, x['filepath'], x['line']
    elif tool == 'yamllint':
        for l in text.splitlines():
            m = re.match(r'^(.*?):(\d+):\d+: \[\w+\] .* \(([\w-]+)\)$', l)
            if m:
                yield m.group(3), m.group(1), int(m.group(2))
    elif tool == 'kube-linter':
        seen = collections.Counter()
        for x in json.loads(text)['Reports'] or []:
            obj = x['Object']['K8sObject']
            image = re.search(r'container image, "([^"]*)"', x['Diagnostic']['Message'])
            same = (x['Check'], x['Object']['Metadata']['FilePath'], obj['Name'], image and image.group(1))
            yield x['Check'], x['Object']['Metadata']['FilePath'], kube_line(x, seen[same])
            seen[same] += 1
    elif tool == 'zizmor':
        for x in json.loads(text):
            for loc in x['locations']:
                if loc['symbolic'].get('kind') != 'Primary':
                    continue
                local = loc['symbolic']['key']['Local']
                path = local.get('given_path') or local['verbatim_path']
                yield x['ident'], path, loc['concrete']['location']['start_point']['row'] + 1
    elif tool == 'checkmake':
        for doc in documents(text):
            for x in doc:
                f, n, code = x['file_name'], x['line_number'], x['rule']
                target = re.search(r'[Tt]arget "([^"]*)"', x['violation'])
                if code == 'minphony' and 'is missing from the Makefile' in x['violation']:
                    code = 'minphony-missing'
                elif code in ('phonydeclared', 'minphony') and target:
                    n = first_rule(f, target.group(1), n)
                yield code, f, n
    elif tool == 'taplo':
        # An error names its file and the line of its mark (`^^^ duplicate key`), then shows
        # the lines it's about, each label (`--- duplicate found here`) under its line. A key
        # written twice is put on the later of the two, as the rule reports it.
        def blocks():
            error, path, first, labelled, shown = None, None, 0, [], None
            for l in text.splitlines() + ['error: end']:
                m = re.match(r'^error: (.*)$', l)
                if m:
                    if error and path:
                        yield error, path, max(labelled, default=first)
                    error = re.sub(r'\W+', '-', m.group(1).strip()).strip('-')
                    path, labelled, shown = None, [], None
                    continue
                m = re.match(r'^\s*┌─ (.*):(\d+):\d+$', l)
                if m and error and not path:
                    path, first = m.group(1), int(m.group(2))
                    continue
                m = re.match(r'^\s*(\d+) │', l)
                if m:
                    shown = int(m.group(1))
                elif shown and re.match(r'^\s*│\s*[-^]+', l):
                    labelled.append(shown)
        yield from blocks()
    elif tool == 'biome':
        for x in (x for doc in documents(text) for x in doc['diagnostics']):
            start = (x['location'].get('start') or {}).get('line', 0)
            if x['category'] == 'lint/suspicious/noDuplicateObjectKeys':
                # It reports a key's first pair, and lists the ones after it, which the rule
                # reports.
                for advice in x.get('advices') or []:
                    if advice.get('start'):
                        yield x['category'], x['location']['path'], advice['start']['line']
            else:
                yield x['category'], x['location']['path'], start
    elif tool == 'cargo-deny':
        # A diagnostic names its crate, and puts its labels on lines of that crate's manifest.
        # A label on what a crate inherits (`{ workspace = true }`) has a second label, on the
        # workspace's manifest: "workspace dependency".
        manifests, workspaces = {}, set()
        for path in subprocess.run(['git', 'ls-files', '*Cargo.toml'], cwd=root, capture_output=True, text=True).stdout.split():
            manifest = open(os.path.join(root, path), errors='replace').read()
            package = re.search(r'(?ms)^\[package\]\s*$.*?^\s*name\s*=\s*"([^"]+)"', manifest)
            if package:
                manifests.setdefault(package.group(1), path)
            if re.search(r'(?m)^\[workspace\]\s*$', manifest):
                workspaces.add(os.path.dirname(path))

        def workspace(path):
            d = os.path.dirname(path)
            while True:
                if d in workspaces:
                    return os.path.join(d, 'Cargo.toml') if d else 'Cargo.toml'
                if not d:
                    return path
                d = os.path.dirname(d)
        for l in text.splitlines():
            if not l.startswith('{'):
                continue
            x = json.loads(l)
            if x.get('type') != 'diagnostic':
                continue
            fields = x['fields']
            crates = [g['Krate']['name'] for g in fields.get('graphs') or [] if 'Krate' in g]
            path = manifests.get(crates[0], '') if crates else ''
            for label in fields.get('labels') or []:
                where = workspace(path) if label.get('message') == 'workspace dependency' else path
                yield fields['code'], where, label['line']
    else:
        sys.exit(f'unknown tool {tool}')


rules = []
for l in open(mapping):
    l = l.rstrip('\n')
    if not l.strip() or l.startswith('#'):
        continue
    l, _, paths = l.partition(' @ ')
    head, _, scope = l.partition(' ~ ')
    rule, *codes = head.split()
    rules.append((rule, codes, scope or None, paths or None))

by_code = collections.defaultdict(set)
for code, f, n in findings():
    by_code[code].add((rel(f), n))
by_rule = collections.defaultdict(set)
for v in json.load(open(semguard))['violations']:
    by_rule[v['rule']].add((rel(v['file']), v['line']))

rows = []
for rule, codes, scope, paths in rules:
    a = by_rule.get(rule, set())
    b = set().union(*[by_code.get(c, set()) for c in codes])
    if scope:
        b = {x for x in b if re.search(scope, line(*x))}
    if paths:
        a = {x for x in a if re.search(paths, x[0])}
        b = {x for x in b if re.search(paths, x[0])}
    rows.append({'rule': rule, 'codes': codes, 'semguard': len(a), tool: len(b), 'both': len(a & b)})
    if not a and not b:
        continue
    print(f'== {rule} ({", ".join(codes)}): semguard {len(a)}, {tool} {len(b)}, both {len(a & b)}')
    for x in sorted(a - b)[:shown]:
        print('   semguard only', f'{x[0]}:{x[1]}', line(*x).strip()[:90])
    for x in sorted(b - a)[:shown]:
        print(f'   {tool} only', f'{x[0]}:{x[1]}', line(*x).strip()[:90])
mapped = {r for r, *_ in rules}
others = {r: len(s) for r, s in by_rule.items() if r not in mapped and '/comment-' not in r}
for rule, n in sorted(others.items(), key=lambda kv: -kv[1]):
    print(f'== {rule} (no {tool} code): semguard {n}')
codes_seen = collections.Counter({c: len(s) for c, s in by_code.items()})
mapped_codes = {c for _, cs, *_ in rules for c in cs}
unmapped = {c: n for c, n in codes_seen.most_common() if c not in mapped_codes}
print(f'== {tool} codes no rule maps: {unmapped}')
if out:
    json.dump({'rules': rows, 'semguardOnly': others, 'incumbentOnly': unmapped}, open(out, 'w'), indent=2)
