# Compares semguard's Rust pack with clippy's lints on one project (RFD0017):
#   python3 rust-compare.py <root> <clippy.json> <semguard.json> <spans.json> <tests.json> [shown]
# clippy.json: `cargo clippy --all-targets --message-format=json -- -A clippy::all -W <each lint in rust-clippy-lints.txt>`,
# with rust-clippy.toml as clippy.toml. semguard.json: `semguard check --format json`. spans.json and tests.json:
# `semguard query --format json "rust:lines(F, N), defined_at(F, File, Line)"` and "rust_test_code(F), defined_at(F, File, Line)".
import json,collections,sys,os
root,clippy,semguard,spans,tests=sys.argv[1:6]; show=int(sys.argv[6]) if len(sys.argv)>6 else 4
lints={l.split()[0]:l.split()[1:] for l in open(os.path.join(os.path.dirname(__file__), 'rust-clippy-lints.txt'))}
S=collections.defaultdict(list)
for r in json.load(open(spans)): S[r['File']].append((r['Line'],r['Line']+r['N']-1,r['F']))
T={r['F'] for r in json.load(open(tests))}
def fn_at(f,l):
    c=[s for s in S.get(f,[]) if s[0]<=l<=s[1]]
    return min(c,key=lambda s:s[1]-s[0])[2] if c else None
def is_test(f,l):
    fn=fn_at(f,l)
    return (fn in T) or f.startswith('tests/') or '/tests/' in f or '/benches/' in f or f.startswith('benches/')
C=collections.defaultdict(set)
for l in open(clippy):
    m=json.loads(l)
    if m.get('reason')!='compiler-message' or not m['message'].get('code'): continue
    sp=[s for s in m['message']['spans'] if s['is_primary']]
    if not sp: continue
    f=sp[0]['file_name']
    if f.startswith('/'):
        if not f.startswith(root): continue
        f=os.path.relpath(f,root)
    C[m['message']['code']['code']].add((f,sp[0]['line_start']))
A=collections.defaultdict(set)
for v in json.load(open(semguard))['violations']: A[v['rule']].add((v['file'],v['line']))
def line(f,l):
    try: return open(os.path.join(root,f)).read().split('\n')[l-1].strip()[:80]
    except Exception: return '?'
per_fn={'deep-nesting','function-size'}
for rule,ls in lints.items():
    a=A.get('rust/'+rule,set()); c=set().union(*[C.get(x,set()) for x in ls])
    ct={x for x in c if is_test(*x)}; c2=c-ct
    if rule in per_fn:
        a=set(); 
        for f,l in A.get('rust/'+rule,set()): a.add((f,fn_at(f,l) or l))
        c2={(f,fn_at(f,l) or l) for f,l in c2}
        key='functions'
    else: key='sites'
    if not a and not c: continue
    print(f'== {rule} ({key}): semguard {len(a)}, clippy {len(c2)} outside tests (+{len(ct)} in tests), both {len(a&c2)}')
    for x in sorted(a-c2, key=str)[:show]: print('   semguard only ', x, '' if rule in per_fn else line(*x))
    for x in sorted(c2-a, key=str)[:show]: print('   clippy only', x, '' if rule in per_fn else line(*x))
