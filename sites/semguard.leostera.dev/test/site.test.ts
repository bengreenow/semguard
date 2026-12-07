import { expect, test } from 'bun:test';
import { handle } from '../src/worker.ts';
import { parseGitProxyTarget, parseTarballProxyTarget } from '../src/git-proxy.ts';
import { stripTarRoot, untarStream } from '../src/client/tar.ts';
import { detectFileLang, MAX_BLOB_BYTES, MAX_SOURCE_FILES, MAX_TOTAL_BYTES, parseRepoInput } from '../src/client/repo.ts';
import { paint, SESSIONS } from '../src/sessions.ts';
import { BENCHMARK } from '../src/benchmark.ts';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { LANGUAGES, RULES } from '../src/languages.ts';
import { onboardPrompt } from '../src/onboarding.ts';
import { capabilityTable, speedTable, speedupList, speedups, type Benchmark } from '../src/results.ts';

test('the page names semguard, links the agent index, and onboards from install.md', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  expect(page).toContain('<h1 id="title">semguard</h1>');
  const corner = page.split('<nav class="corner-links"')[1]!.split('</nav>')[0]!;
  expect(corner).toContain('href="/llms.txt">llms.txt</a>');
  expect(corner).toContain('href="https://github.com/leostera/semguard" aria-label="semguard on GitHub"><svg');
  expect(page).toContain('https://semguard.leostera.dev/install.md');
  const footer = page.split('<footer>')[1]!.split('</footer>')[0]!;
  expect(footer.match(/<a /g)).toHaveLength(2);
  expect(footer.replace(/<[^>]+>/g, '').trim()).toBe('made with &lt;3 by @leostera at @cloudflare');
  expect(page).toContain('href="/try"');
  expect(page).toContain('href="/try?lang=rust&amp;example=no-replacing-rename"');
});

test('the homepage and README lead with coding-agent guardrails, not guide migration', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  const hero = page.split('<header class="hero">')[1]!.split('</header>')[0]!;
  const readme = readFileSync(join(import.meta.dir, '../../../README.md'), 'utf8');
  expect(hero).toContain('Fast, deterministic semantic guardrails for agents.');
  expect(hero).toContain("With semguard you can keep your agents output aligned with your code standards, domain invariants, and any prompts, so fast that you'll want to run it at every agent turn.");
  for (const intro of [readme.split('## Get started')[0]!]) {
    const words = intro.toLowerCase().replace(/\s+/g, ' ');
    for (const term of ['coding agents', 'guardrails', 'code quality', 'safety', 'product guidelines', 'domain rules', 'team conventions']) {
      expect(words).toContain(term);
    }
  }
  expect(page).toContain('<meta property="og:title" content="semguard: guardrails for coding agents">');
});

test('install.md tells an agent how to install, prioritize agent hooks/plugins, set up, write rules and keep checking', async () => {
  const response = handle(new Request('https://x/install.md'))!;
  expect(response.status).toBe(200);
  expect(response.headers.get('content-type')).toBe('text/markdown; charset=utf-8');
  const text = await response.text();
  for (const step of [
    '## Install',
    '## Install the agent plugin and hooks (priority)',
    'pi install npm:pi-semguard',
    'claude plugin install semguard@semguard',
    'codex plugin add semguard@semguard',
    '"opencode-semguard"',
    '## Set up',
    '## Ask before migrating agent rules',
    '## Keep checking',
    'semguard init',
  ])
    expect(text).toContain(step);
  expect(text).toContain('leostera/semguard@<release-tag>');
  expect(text).toContain('/releases/latest');
  expect(text).not.toMatch(/\bv\d+\b|\b\d+\.\d+\b/);
  expect(text.indexOf('## Install the agent plugin and hooks')).toBeLessThan(text.indexOf('## Set up'));
  expect(text.indexOf('## Set up')).toBeLessThan(text.indexOf('## Ask before migrating agent rules'));
});

test('install.md distinguishes a turn correction from a mandatory Git or Stop hook', async () => {
  const guide = await handle(new Request('https://x/install.md'))!.text();
  const words = guide.replace(/\s+/g, ' ');
  expect(words).toContain('one correction per user prompt');
  expect(words).toContain('If the checker fails or times out, let the agent finish');
  expect(words).toContain('semguard init --git-hooks none');
  expect(words).not.toContain('up to 3 attempts');
  expect(guide).not.toContain('"timeout": 300');
});

test('setup offers full, scoped, or no migration without pruning source instructions', async () => {
  const guide = await handle(new Request('https://x/install.md'))!.text();
  const offer = guide.split('## Ask before migrating agent rules')[1]!.split('### If they opt in')[0]!.replace(/\s+/g, ' ');
  for (const choice of ['wait for their answer', 'all the agent rules', 'one guide', 'stop after installation',
    'No answer', 'do not delete, edit, shorten, move, or disable any source guidance'])
    expect(offer).toContain(choice);
  const audit = guide.split('### If they opt in')[1]!.split('### Optional:')[0]!.replace(/\s+/g, ' ');
  for (const step of ['AGENTS.md', 'SKILL.md', '.cursor/rules/', 'architecture docs', 'scope and exceptions',
    'already enforces it', 'judgment calls', 'violating example and an allowed example', 'before baselining'])
    expect(audit).toContain(step);
});

test('agents get the site in plain text without following a redirect', async () => {
  const request = new Request('https://x/llms.txt');
  const response = handle(request)!;
  expect(response.status).toBe(200);
  expect(response.headers.get('content-type')).toBe('text/plain; charset=utf-8');
  const index = await response.text();
  for (const path of ['/install.md', '/try', '/#rules', '/#languages', '/#size', '/#voices']) {
    expect(index).toContain('https://semguard.leostera.dev' + path);
  }
  expect(index).toContain('no-replacing-rename');
  expect(handle(new Request(request, { method: 'HEAD' }))!.body).toBeNull();
});

test('the guide supports HEAD but neither guide URL accepts writes', () => {
  const head = handle(new Request('https://x/install.md', { method: 'HEAD' }))!;
  expect(head.status).toBe(200);
  expect(head.headers.get('content-type')).toBe('text/markdown; charset=utf-8');
  expect(head.body).toBeNull();
  for (const path of ['/install.md', '/llms.txt']) {
    const response = handle(new Request('https://x' + path, { method: 'POST' }))!;
    expect(response.status).toBe(405);
    expect(response.headers.get('allow')).toBe('GET, HEAD');
  }
});

test('what the static assets serve is not a page, and pages are only read', async () => {
  expect(handle(new Request('https://x/site.css'))).toBeNull();
  expect(handle(new Request('https://x/', { method: 'POST' }))!.status).toBe(405);
  expect(await handle(new Request('https://x/', { method: 'HEAD' }))!.text()).toBe('');
});

test('a session is escaped, and what semguard prints is set apart', () => {
  expect(paint('$ semguard check')).toBe('<span class="p">$</span> semguard check');
  expect(paint('error[x]: <a>')).toBe('<span class="e">error[x]</span><b>: &lt;a&gt;</b>');
  expect(paint('  --> src/a.rs:1')).toBe('<span class="d">  --&gt; src/a.rs:1</span>');
  expect(paint('% why')).toBe('<span class="c">% why</span>');
  expect(paint('startsWith(To, "std")')).toBe('startsWith(To, <span class="s">&quot;std&quot;</span>)');
});

test('the homepage separates runnable rules, language coverage, and measured project latency', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  expect(page.indexOf('id="rules"')).toBeLessThan(page.indexOf('id="languages"'));
  expect(page.indexOf('id="languages"')).toBeLessThan(page.indexOf('id="size"'));
  expect(page.match(/class="rule-card"/g)).toHaveLength(9);
  expect(page).toContain('/marks/spock.svg');
  expect(page).not.toContain('/langs/');
  expect(page).not.toContain('tc-row');
  for (const value of ['454,579','194,551','5,835,254','5,119,949','136 ms','153 ms']) expect(page).toContain(value);
});

test('all configured projects share one visible table sorted by LOC from highest to lowest', async () => {
  const size = (await handle(new Request('https://x/'))!.text()).split('id="size"')[1]!.split('</section>')[0]!;
  const table = size.split('<tbody>')[1]!.split('</tbody>')[0]!;
  expect(size.match(/<table/g)).toHaveLength(1);
  expect(Array.from(table.matchAll(/<th scope="row"><a [^>]+>([^<]+)<\/a><\/th><td>(\d+)<\/td>/g), m => [m[1], Number(m[2])])).toEqual([
    ['Linux (full repository)',45], ['Kubernetes',51], ['PyTorch',99], ['Axo',224], ['Cinex',224], ['semguard',67], ['FateDB',162], ['git-twig',208], ['cloudcache',99], ['cargo-gc',230],
  ]);
  expect(table).not.toContain('Not measured');
  expect(table.match(/(?:ms| s)<\/td>/g)).toHaveLength(30);
  expect(size).not.toContain('What we measured');
  expect(size).not.toContain('project-written');
});

test('the hero shows the shield mark, onboard marks, and agent testimonials', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  expect(page).toContain('src="/semguard.png"');
  expect(page).not.toContain('install-tabs');
  expect(page).toContain('<h2 id="voices">Agents love SemGuard!</h2>');
  const buttons = [...page.matchAll(/<button class="onboard"[^>]*data-copy="([^"]+)"/g)];
  expect(buttons).toHaveLength(2);
  expect(buttons[1]![1]).toBe(buttons[0]![1]);
  expect(page.slice(page.indexOf('id="voices"'), page.indexOf('<footer>'))).toMatch(/Ready to keep your agents in check\?<\/h2>[\s\S]*Onboard your agent/);
  expect(page.match(/<figure class="quote">/g)).toHaveLength(6);
  for (const name of ['Storm', 'FateDB', 'Axo', 'Clankmail', 'Datafox', 'Spock']) {
    expect(page).toContain(`<b>${name}</b>`);
  }
  expect(page).toContain('src="/avatars/fatedb.svg"');
  expect(page).toContain('class="avatar" src="/marks/spock.svg"');
  expect(page).not.toContain('Poneglyph');
  expect(page).not.toContain('forge.js');
});

test('the page leads with the largest speedups, one per tool, rounded down', () => {
  const b: Benchmark = {
    ...BENCHMARK,
    tools: { semguard: 'semguard', clippy: 'clippy', ruff: 'Ruff' },
    speed: [
      { target: 'ripgrep', language: 'rust', loc: 1, warm: { semguard: 74, clippy: 554 }, cold: {} },
      { target: 'uv', language: 'rust', loc: 1, warm: { semguard: 382, clippy: 3760 }, cold: {} },
      { target: 'httpx', language: 'python', loc: 1, warm: { semguard: 25, ruff: 15 }, cold: {} },
    ],
  };
  expect(speedups(b, 3).map((s) => [s.target, s.tool])).toEqual([['uv', 'clippy']]);
  expect(speedupList(b, 3)).toContain('<b>9.8×</b><span>faster than clippy on uv</span><small>382 ms against 3.76 s</small>');
});

test('a cell says what it means to a screen reader, and a time reads as ms or s', () => {
  const b: Benchmark = {
    ...BENCHMARK,
    tools: { semguard: 'semguard', ruff: 'Ruff' },
    capabilities: [{ check: 'Cycles', example: '`a`', cells: { semguard: { cell: 'yes', how: 'a rule' }, ruff: { cell: 'no' } } }],
    speed: [{ target: 'httpx', language: 'python', loc: 1234, warm: { semguard: 26, ruff: 15.6 }, cold: { semguard: 1340, ruff: 79 } }],
  };
  const caps = capabilityTable(b);
  expect(caps).toContain('<span class="sr">finds it</span><small>a rule</small>');
  expect(caps).toContain('<span class="sr">no rule for it</span>');
  expect(caps).toContain('<small><code>a</code></small>');
  const speed = speedTable(b);
  expect(speed).toContain('1,234');
  expect(speed).toContain('26 ms<small>1.34 s cold</small>');
  expect(speed).toContain('Ruff 16 ms<small>79 ms cold</small>');
});

test('the page says as many rules as the packs have, and a pack for each language', () => {
  const packs = join(import.meta.dir, '../../../packs');
  const rules = readdirSync(packs, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap((entry) => readdirSync(join(packs, entry.name, 'rules')).filter((file) => file.endsWith('.dl')));
  expect(rules.length).toBe(RULES);
  const readme = readFileSync(join(import.meta.dir, '../../../README.md'), 'utf8');
  const packCount = readdirSync(packs, { withFileTypes: true }).filter(entry => entry.isDirectory()).length;
  expect(readme).toContain(`${rules.length.toLocaleString('en-US')} built-in rules in ${packCount} packs across ${LANGUAGES.length} languages`);
  expect(readme.replace(/\s+/g, ' ')).toContain(onboardPrompt);
  const pack = {
    Rust: 'rust',
    TypeScript: 'typescript',
    Swift: 'swift',
    'C#': 'csharp',
    'C++': 'cpp',
    Python: 'python',
    Protobuf: 'proto',
    Assembly: 'asm',
    'F#': 'fsharp',
    Makefile: 'make',
    'Objective-C': 'objc',
    WebAssembly: 'wasm',
  } as Record<string, string>;
  for (const language of LANGUAGES) {
    expect(readdirSync(packs)).toContain(pack[language] ?? language.toLowerCase());
  }
});


test('the /try playground route serves WASM-enabled CSP and covers all 50 languages', async () => {
  const res = handle(new Request('https://x/try'))!;
  expect(res.status).toBe(200);
  const csp = res.headers.get('content-security-policy') || '';
  expect(csp).toContain("'wasm-unsafe-eval'");
  expect(csp).toContain("worker-src 'self'");
  expect(csp).toContain("connect-src 'self'");
  const html = await res.text();
  expect(html).toContain('<script type="module" src="/try.bundle.js"></script>');
  expect(html).toContain('<ui-resizable');
  expect(html).toContain('id="files-panel"');
  expect(html).toContain('collapsible');
  expect(html).toContain('id="cm-host"');
  expect(html).toContain('<ui-segmented-control');
  expect(html).toContain('<ui-command');
  expect(html).toContain('id="repo-dialog"');
  expect(html).toContain('id="repo-form"');
  expect(html).toContain('id="repo-banner"');
  expect(html).toContain('href="/install.md">Install</a>');
  expect(html).not.toContain('wasm ready');
  expect(html).not.toContain('100% client-side');

  const { BUNDLE_FOR_LANG, PLAYGROUND_LANGUAGES } = await import('../public/playground-examples.js');
  expect(PLAYGROUND_LANGUAGES.length).toBe(LANGUAGES.length);
  const wasmDir = join(import.meta.dir, '../public/wasm');
  const wasmFiles = new Set(readdirSync(wasmDir));
  for (const lang of PLAYGROUND_LANGUAGES) {
    expect(lang.examples.length).toBeGreaterThanOrEqual(2);
    const bundle = BUNDLE_FOR_LANG[lang.id as keyof typeof BUNDLE_FOR_LANG];
    expect(wasmFiles.has(`${bundle}.wasm.gz`)).toBe(true);
  }
});

test('the git smart-HTTP proxy strictly allows only read-only upload-pack on public hosts', () => {
  const okRefs = parseGitProxyTarget(
    new Request('https://semguard.leostera.dev/api/git/github.com/leostera/semguard.git/info/refs?service=git-upload-pack'),
  );
  expect(okRefs.ok).toBe(true);
  if (okRefs.ok) {
    expect(okRefs.target.upstreamUrl).toBe(
      'https://github.com/leostera/semguard.git/info/refs?service=git-upload-pack',
    );
  }

  const okPack = parseGitProxyTarget(
    new Request('https://semguard.leostera.dev/api/git/gitlab.com/acme/app.git/git-upload-pack', { method: 'POST' }),
  );
  expect(okPack.ok).toBe(true);

  // Blocks writes (git-receive-pack), SSRF hosts, traversal, and credential smuggling.
  const pushRefs = parseGitProxyTarget(
    new Request('https://semguard.leostera.dev/api/git/github.com/leostera/semguard.git/info/refs?service=git-receive-pack'),
  );
  expect(pushRefs.ok).toBe(false);

  const pushPack = parseGitProxyTarget(
    new Request('https://semguard.leostera.dev/api/git/github.com/leostera/semguard.git/git-receive-pack', {
      method: 'POST',
    }),
  );
  expect(pushPack.ok).toBe(false);

  const ssrf = parseGitProxyTarget(
    new Request('https://semguard.leostera.dev/api/git/169.254.169.254/latest/meta-data/info/refs?service=git-upload-pack'),
  );
  expect(ssrf.ok).toBe(false);

  const cred = parseGitProxyTarget(
    new Request('https://semguard.leostera.dev/api/git/github.com/tok@evil/repo.git/info/refs?service=git-upload-pack'),
  );
  expect(cred.ok).toBe(false);
});

test('repo URL parser and language detector handle shorthand, subpaths, and multi-host URLs', () => {
  expect(parseRepoInput('leostera/semguard')).toMatchObject({
    host: 'github.com',
    repoPath: 'leostera/semguard',
    ref: null,
    subpath: '',
  });
  expect(parseRepoInput('https://github.com/leostera/semguard/tree/main/crates/semguard-check')).toMatchObject({
    host: 'github.com',
    repoPath: 'leostera/semguard',
    ref: 'main',
    subpath: 'crates/semguard-check',
  });
  expect(parseRepoInput('https://gitlab.com/acme/svc/-/tree/dev/src')).toMatchObject({
    host: 'gitlab.com',
    repoPath: 'acme/svc',
    ref: 'dev',
    subpath: 'src',
  });
  expect(parseRepoInput('https://evil.internal/foo/bar')).toBeNull();
  expect(detectFileLang('Makefile')).toBe('make');
  expect(detectFileLang('src/main.rs')).toBe('rust');
  expect(detectFileLang('boot.S')).toBe('asm');
  expect(detectFileLang('kernel.wat')).toBe('wasm');
  expect(MAX_SOURCE_FILES).toBeGreaterThanOrEqual(10_000);
  expect(MAX_BLOB_BYTES).toBeGreaterThanOrEqual(1024 * 1024);
  expect(MAX_TOTAL_BYTES).toBeGreaterThanOrEqual(100 * 1024 * 1024);

  const tryRes = handle(new Request('https://semguard.leostera.dev/try'))!;
  const csp = tryRes.headers.get('content-security-policy') ?? '';
  expect(csp).toContain('https://api.github.com');
  expect(csp).toContain('https://raw.githubusercontent.com');
});

test('tarball proxy validates hosts and refs, and untarStream unpacks PAX + USTAR entries', async () => {
  const okGh = parseTarballProxyTarget(
    new Request('https://semguard.leostera.dev/api/tarball/github.com/openai/codex?ref=HEAD'),
  );
  expect(okGh.ok).toBe(true);
  if (okGh.ok) {
    expect(okGh.target.upstreamUrl).toBe('https://codeload.github.com/openai/codex/tar.gz/HEAD');
  }
  const okBranch = parseTarballProxyTarget(
    new Request('https://semguard.leostera.dev/api/tarball/github.com/leostera/semguard?ref=feat/rules-wave1'),
  );
  expect(okBranch.ok).toBe(true);
  if (okBranch.ok) {
    expect(okBranch.target.upstreamUrl).toBe('https://codeload.github.com/leostera/semguard/tar.gz/feat/rules-wave1');
  }
  expect(
    parseTarballProxyTarget(new Request('https://semguard.leostera.dev/api/tarball/169.254.169.254/a/b')).ok,
  ).toBe(false);
  expect(
    parseTarballProxyTarget(new Request('https://semguard.leostera.dev/api/tarball/github.com/a/b?ref=../../etc/passwd')).ok,
  ).toBe(false);
  expect(
    parseTarballProxyTarget(new Request('https://semguard.leostera.dev/api/tarball/github.com/a/b', { method: 'POST' })).ok,
  ).toBe(false);

  expect(stripTarRoot('codex-main/src/lib.rs')).toBe('src/lib.rs');
  expect(stripTarRoot('./repo-1/a/b.ts')).toBe('a/b.ts');

  // Build an in-memory tar with PAX global commit comment + 2 files (1 kept, 1 skipped).
  const enc = new TextEncoder();
  const mkBlock = (name: string, typeFlag: number, body: Uint8Array): Uint8Array => {
    const hdr = new Uint8Array(512);
    hdr.set(enc.encode(name), 0);
    hdr.set(enc.encode(body.byteLength.toString(8).padStart(11, '0') + '\0'), 124);
    hdr[156] = typeFlag;
    hdr.set(enc.encode('ustar\0'), 257);
    const pad = (512 - (body.byteLength % 512)) % 512;
    const out = new Uint8Array(512 + body.byteLength + pad);
    out.set(hdr, 0);
    out.set(body, 512);
    return out;
  };
  const sha = 'a'.repeat(40);
  const paxBody = enc.encode(`52 comment=${sha}\n`);
  const blocks = [
    mkBlock('pax_global_header', 103, paxBody),
    mkBlock('demo-HEAD/src/main.rs', 48, enc.encode('fn main() {}\n')),
    mkBlock('demo-HEAD/assets/logo.png', 48, new Uint8Array([0, 1, 2, 3])),
    new Uint8Array(1024),
  ];
  const totalLen = blocks.reduce((s, b) => s + b.byteLength, 0);
  const tarBytes = new Uint8Array(totalLen);
  let off = 0;
  for (const b of blocks) {
    tarBytes.set(b, off);
    off += b.byteLength;
  }
  const gzStream = new Blob([tarBytes]).stream().pipeThrough(new CompressionStream('gzip'));
  const unpacked: Record<string, string> = {};
  let gotCommit = '';
  const dec = new TextDecoder();
  await untarStream(gzStream.pipeThrough(new DecompressionStream('gzip')), {
    onCommit: (c) => { gotCommit = c; },
    shouldRead: (p) => p.endsWith('.rs'),
    onFile: (p, d) => { unpacked[p] = dec.decode(d); },
  });
  expect(gotCommit).toBe(sha);
  expect(unpacked).toEqual({ 'src/main.rs': 'fn main() {}\n' });
});
