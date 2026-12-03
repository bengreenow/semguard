# Compares semguard's bash pack with ShellCheck on one project (RFD0016):
#   python3 shell-compare.py <root> <shellcheck.json> <semguard.json> [shown] [--json out.json]
# shellcheck.json: `find . -name '*.sh' -print0 | xargs -0 shellcheck -f json` at <root>, with
# ShellCheck's defaults and the project's own directives (no `-e`, no `-S`). Its output is one
# JSON array per batch xargs runs; this reads them all. semguard.json: `semguard check
# --no-cache --format json` at <root>, with a semguard.toml that turns the bash pack's off
# rules on (packs = ["bash"], warn = [...]). Rules and codes: bash-shellcheck.txt.
#
# SC2086 is every unquoted expansion; a rule that reports it in one place is compared there:
# unquoted-destructive-argument on lines that run rm, mv, cp, chmod or chown,
# unquoted-single-bracket-test on lines with a `[ ]` test.
import collections, json, os, re, sys

args = [a for a in sys.argv[1:] if not a.startswith('--')]
out = sys.argv[sys.argv.index('--json') + 1] if '--json' in sys.argv else None
if out:
    args.remove(out)
root, shellcheck, semguard = args[:3]
shown = int(args[3]) if len(args) > 3 else 4
here = os.path.dirname(os.path.abspath(__file__))
codes = {l.split()[0]: [int(c[2:]) for c in l.split()[1:]] for l in open(os.path.join(here, 'bash-shellcheck.txt'))}
scope = {
    'unquoted-destructive-argument': r'(^|[;&|(]\s*|\s)(sudo\s+)?(rm|mv|cp|chmod|chown)\s',
    'unquoted-single-bracket-test': r'(^|\s)\[\s',
}


def rel(path):
    return os.path.normpath(os.path.relpath(os.path.join(root, path), root))


def line(f, n):
    try:
        return open(os.path.join(root, f), errors='replace').read().split('\n')[n - 1]
    except OSError:
        return ''


found = []
text = open(shellcheck).read()
for batch in re.findall(r'^\[.*\]$', text, re.M):
    found.extend(json.loads(batch))
by_code = collections.defaultdict(set)
for x in found:
    by_code[x['code']].add((rel(x['file']), x['line']))
by_rule = collections.defaultdict(set)
for v in json.load(open(semguard))['violations']:
    pack, rule = v['rule'].split('/', 1)
    if pack == 'bash':
        by_rule[rule].add((rel(v['file']), v['line']))

rows = []
for rule, cs in codes.items():
    a = by_rule.get(rule, set())
    b = set().union(*[by_code.get(c, set()) for c in cs])
    if rule in scope:
        b = {x for x in b if re.search(scope[rule], line(*x)) and '[[' not in line(*x)}
    rows.append({'rule': rule, 'codes': [f'SC{c}' for c in cs], 'semguard': len(a), 'shellcheck': len(b), 'both': len(a & b)})
    if not a and not b:
        continue
    print(f'== {rule} ({", ".join(rows[-1]["codes"])}): semguard {len(a)}, shellcheck {len(b)}, both {len(a & b)}')
    for x in sorted(a - b)[:shown]:
        print('   semguard only  ', f'{x[0]}:{x[1]}', line(*x).strip()[:90])
    for x in sorted(b - a)[:shown]:
        print('   shellcheck only', f'{x[0]}:{x[1]}', line(*x).strip()[:90])
others = {r: len(s) for r, s in by_rule.items() if r not in codes and not r.startswith('comment-')}
for rule, n in sorted(others.items(), key=lambda kv: -kv[1]):
    print(f'== {rule} (no ShellCheck code): semguard {n}')
if out:
    json.dump({'rules': rows, 'semguardOnly': others}, open(out, 'w'), indent=2)
