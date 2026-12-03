import { expect, test } from 'bun:test';
import { handle } from '../src/worker.ts';
import { parseGitProxyTarget } from '../src/git-proxy.ts';
import { detectFileLang, MAX_BLOB_BYTES, MAX_SOURCE_FILES, MAX_TOTAL_BYTES, parseRepoInput } from '../src/client/repo.ts';
import { paint, SESSIONS } from '../src/sessions.ts';
import { BENCHMARK } from '../src/benchmark.ts';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { LANGUAGES, RULES } from '../src/languages.ts';
import { capabilityTable, speedTable, speedupList, speedups, type Benchmark } from '../src/results.ts';

test('the page names semguard, shows every session, and onboards from llms.txt', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  expect(page).toContain('<h1 id="title">semguard</h1>');
  for (const session of SESSIONS) expect(page).toContain(`role="tabpanel" id="shot-${session.id}"`);
  expect(page).toContain('https://semguard.leostera.dev/llms.txt');
  expect(page).toContain('error[env-chokepoint]');
});

test('llms.txt tells an agent how to install, set up, write rules and keep checking', async () => {
  const text = await handle(new Request('https://x/llms.txt'))!.text();
  for (const step of ['## Install', '## Set up', '## Write the project', '## Keep checking', 'semguard init'])
    expect(text).toContain(step);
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

test('the page has both tables, from the benchmark, with clean user-facing provenance', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  for (const row of BENCHMARK.capabilities) expect(page).toContain(row.check);
  for (const row of BENCHMARK.speed) expect(page).toContain(`<th scope="row">${row.target}<small>`);
  for (const tool of Object.values(BENCHMARK.tools)) expect(page).toContain(`>${tool}<small>`);
  expect(page).toContain('methodology &amp; raw runs');
  expect(page).not.toContain('at load ');
  expect(page).toContain('- uses: leostera/semguard@v0');
});

test('the hero shows the shield mark, language logos, and real agent screenshots', async () => {
  const page = await handle(new Request('https://x/'))!.text();
  expect(page).toContain('src="/semguard.png"');
  expect(page).not.toContain('install-tabs');
  for (const lang of ['rust', 'typescript', 'swift', 'csharp', 'python', 'go', 'java']) {
    expect(page).toContain(`src="/langs/${lang}.svg"`);
  }
  for (const agent of ['codex', 'claude', 'pi', 'opencode']) {
    expect(page).toContain(`src="/shots/${agent}.webp"`);
  }
  for (const name of ['Storm', 'Poneglyph', 'Axo', 'Clankmail', 'Datafox', 'Spock']) {
    expect(page).toContain(`<b>${name}</b>`);
  }
  expect(page).toContain('<dialog class="lightbox"');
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
