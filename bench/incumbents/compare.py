# Compares a semguard pack's findings with an incumbent's on one project, by file and line
# (RFD0016):
#   python3 compare.py <map> <tool> <root> <incumbent.json> <semguard.json> [shown] [--json out.json]
#
# <map> is `<lang>-<tool>.txt`: each line a semguard rule, the incumbent's codes for the same
# check, and optionally ` ~ ` and a regex a line must match for the incumbent's finding to
# count (ShellCheck's SC2086 is every unquoted expansion; a rule that reports it in one place
# is compared there). <tool> says how to read <incumbent.json>:
#   shellcheck  `shellcheck -f json` (one array per batch xargs runs)
#   squawk      `squawk --reporter json` (one array per run; lines from 0)
#   sqlfluff    `sqlfluff lint --format json`
#   actionlint  `actionlint -format '{{json .}}'`
#   zizmor      `zizmor --format json`
# <semguard.json> is `semguard check --no-cache --format json` at <root>, with a semguard.toml
# that turns the pack's off rules on, so each is measured.
import collections, json, os, re, sys

args = [a for a in sys.argv[1:] if not a.startswith('--')]
out = sys.argv[sys.argv.index('--json') + 1] if '--json' in sys.argv else None
if out:
    args.remove(out)
mapping, tool, root, incumbent, semguard = args[:5]
shown = int(args[5]) if len(args) > 5 else 4


def rel(path):
    return os.path.normpath(os.path.relpath(os.path.join(root, path), root))


def line(f, n):
    try:
        return open(os.path.join(root, f), errors='replace').read().split('\n')[n - 1]
    except OSError:
        return ''


def arrays(text):
    for batch in re.findall(r'^\[.*\]$', text, re.M):
        yield from json.loads(batch)


def findings():
    text = open(incumbent).read()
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
            yield x['kind'], x['filepath'], x['line']
    elif tool == 'zizmor':
        for x in json.loads(text):
            for loc in x['locations']:
                if loc['symbolic'].get('kind') != 'Primary':
                    continue
                path = loc['symbolic']['key']['Local']['given_path']
                yield x['ident'], path, loc['concrete']['location']['start_point']['row'] + 1
    else:
        sys.exit(f'unknown tool {tool}')


rules = []
for l in open(mapping):
    l = l.rstrip('\n')
    if not l.strip() or l.startswith('#'):
        continue
    head, _, scope = l.partition(' ~ ')
    rule, *codes = head.split()
    rules.append((rule, codes, scope or None))

by_code = collections.defaultdict(set)
for code, f, n in findings():
    by_code[code].add((rel(f), n))
by_rule = collections.defaultdict(set)
for v in json.load(open(semguard))['violations']:
    by_rule[v['rule']].add((rel(v['file']), v['line']))

rows = []
for rule, codes, scope in rules:
    a = by_rule.get(rule, set())
    b = set().union(*[by_code.get(c, set()) for c in codes])
    if scope:
        b = {x for x in b if re.search(scope, line(*x))}
    rows.append({'rule': rule, 'codes': codes, 'semguard': len(a), tool: len(b), 'both': len(a & b)})
    if not a and not b:
        continue
    print(f'== {rule} ({", ".join(codes)}): semguard {len(a)}, {tool} {len(b)}, both {len(a & b)}')
    for x in sorted(a - b)[:shown]:
        print('   semguard only', f'{x[0]}:{x[1]}', line(*x).strip()[:90])
    for x in sorted(b - a)[:shown]:
        print(f'   {tool} only', f'{x[0]}:{x[1]}', line(*x).strip()[:90])
mapped = {r for r, _, _ in rules}
others = {r: len(s) for r, s in by_rule.items() if r not in mapped and '/comment-' not in r}
for rule, n in sorted(others.items(), key=lambda kv: -kv[1]):
    print(f'== {rule} (no {tool} code): semguard {n}')
codes_seen = collections.Counter({c: len(s) for c, s in by_code.items()})
mapped_codes = {c for _, cs, _ in rules for c in cs}
unmapped = {c: n for c, n in codes_seen.most_common() if c not in mapped_codes}
print(f'== {tool} codes no rule maps: {unmapped}')
if out:
    json.dump({'rules': rows, 'semguardOnly': others, 'incumbentOnly': unmapped}, open(out, 'w'), indent=2)
