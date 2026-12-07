/**
 * In-browser Git repository fetcher powered by `ply` (smart-HTTP protocol v2).
 * Uses `blob:none` tree-first checkout so binaries, images, lockfiles, and vendored
 * directories are skipped before a single blob is downloaded over the wire.
 */
import { operation } from 'ply';
import { checkoutTree, type CheckoutEntry } from 'ply/checkout';
import { fetchPack } from 'ply/client';
import { untarStream } from './tar.ts';

export interface ParsedRepo {
  host: string;
  repoPath: string;
  displayName: string;
  webUrl: string;
  ref: string | null;
  subpath: string;
  queryValue: string;
}

export interface RepoProgress {
  stage: 'connect' | 'tree' | 'blobs' | 'wasm' | 'check';
  message: string;
  detail?: string;
}

export interface FetchedRepo {
  spec: ParsedRepo;
  ref: string;
  commit: string;
  source: 'tarball' | 'direct' | 'proxy';
  files: Record<string, string>;
  hasOwnConfig: boolean;
  detectedLanguages: string[];
  totalEntries: number;
  totalSourceEntries: number;
  fetchedFiles: number;
  skippedByCap: number;
  skippedBinaryOrLarge: number;
  fetchMs: number;
}

export const MAX_SOURCE_FILES = 15_000;
export const MAX_BLOB_BYTES = 2 * 1024 * 1024;
export const MAX_TOTAL_BYTES = 150 * 1024 * 1024;
const BLOB_BATCH_SIZE = 200;
const RAW_CONCURRENCY = 48;

const ALLOWED_HOSTS = new Set([
  'github.com',
  'gitlab.com',
  'codeberg.org',
  'bitbucket.org',
  'git.sr.ht',
  'gitea.com',
]);

const SKIP_DIRS = new Set([
  'node_modules',
  '.git',
  'target',
  'dist',
  'build',
  'out',
  '.next',
  '.nuxt',
  '.svelte-kit',
  '.venv',
  'venv',
  '__pycache__',
  'vendor',
  'third_party',
  'pods',
  '.gradle',
  '.shards',
  '_build',
  'deps',
  '.zig-cache',
  'zig-out',
  '.cache',
  'coverage',
  '.turbo',
  '.output',
]);

const SKIP_FILES = new Set([
  'package-lock.json',
  'pnpm-lock.yaml',
  'yarn.lock',
  'cargo.lock',
  'bun.lock',
  'bun.lockb',
  'poetry.lock',
  'composer.lock',
  'gemfile.lock',
  'flake.lock',
  'pubspec.lock',
  'mix.lock',
  'go.sum',
]);

const EXACT_LANG_FILES: Record<string, string> = {
  makefile: 'make',
  gnumakefile: 'make',
};

const EXT_TO_LANG: Record<string, string> = {
  rs: 'rust',
  ts: 'typescript',
  tsx: 'typescript',
  mts: 'typescript',
  cts: 'typescript',
  js: 'typescript',
  jsx: 'typescript',
  mjs: 'typescript',
  cjs: 'typescript',
  py: 'python',
  pyi: 'python',
  swift: 'swift',
  cs: 'csharp',
  go: 'go',
  java: 'java',
  c: 'c',
  h: 'c',
  cpp: 'cpp',
  cc: 'cpp',
  cxx: 'cpp',
  hpp: 'cpp',
  hh: 'cpp',
  hxx: 'cpp',
  php: 'php',
  rb: 'ruby',
  sh: 'bash',
  bash: 'bash',
  zsh: 'zsh',
  kt: 'kotlin',
  kts: 'kotlin',
  ml: 'ocaml',
  mli: 'ocaml',
  erl: 'erlang',
  hrl: 'erlang',
  ex: 'elixir',
  exs: 'elixir',
  hs: 'haskell',
  lean: 'lean',
  zig: 'zig',
  gd: 'gdscript',
  verse: 'verse',
  lua: 'lua',
  proto: 'proto',
  gleam: 'gleam',
  jl: 'julia',
  nix: 'nix',
  odin: 'odin',
  dl: 'datalog',
  pro: 'prolog',
  res: 'rescript',
  resi: 'rescript',
  sql: 'sql',
  spock: 'spock',
  toml: 'toml',
  yaml: 'yaml',
  yml: 'yaml',
  json: 'json',
  jsonc: 'json',
  s: 'asm',
  asm: 'asm',
  carbon: 'carbon',
  clj: 'clojure',
  cljs: 'clojure',
  cljc: 'clojure',
  edn: 'clojure',
  cr: 'crystal',
  d: 'd',
  di: 'd',
  dart: 'dart',
  fs: 'fsharp',
  fsi: 'fsharp',
  fsx: 'fsharp',
  f90: 'fortran',
  f95: 'fortran',
  f03: 'fortran',
  f08: 'fortran',
  f: 'fortran',
  for: 'fortran',
  mk: 'make',
  mak: 'make',
  mojo: 'mojo',
  m: 'objc',
  mm: 'objc',
  pl: 'perl',
  pm: 'perl',
  t: 'perl',
  pony: 'pony',
  wat: 'wasm',
  wast: 'wasm',
};

/** Config/data languages stay opt-in unless explicitly listed in the repo's semguard.toml. */
const OPT_IN_LANGS = new Set(['toml', 'yaml', 'json']);

const MANIFEST_NAMES = new Set([
  'semguard.toml',
  'cargo.toml',
  'package.json',
  'wrangler.jsonc',
  'wrangler.json',
  'tsconfig.json',
  'go.mod',
  'pyproject.toml',
  'package.swift',
  'composer.json',
  'gemfile',
  'mix.exs',
  'gleam.toml',
  'dune-project',
  'build.zig',
  'project.godot',
  'pubspec.yaml',
  'shard.yml',
  'lakefile.lean',
  'lakefile.toml',
  'flake.nix',
  'pom.xml',
  'build.gradle',
  'build.gradle.kts',
  'deps.edn',
  'project.clj',
  'dub.json',
  'dub.sdl',
  'makefile',
  'gnumakefile',
]);

/** Detects which of semguard's 50 languages a file path belongs to, or null. */
export function detectFileLang(path: string): string | null {
  const base = path.split('/').pop() ?? path;
  const lowerBase = base.toLowerCase();
  if (lowerBase in EXACT_LANG_FILES) return EXACT_LANG_FILES[lowerBase]!;
  if (base.endsWith('.🔥')) return 'mojo';
  const dot = base.lastIndexOf('.');
  if (dot <= 0) return null;
  const ext = base.slice(dot + 1);
  if (ext === 'S') return 'asm';
  return EXT_TO_LANG[ext.toLowerCase()] ?? null;
}

/** Parses `owner/repo`, GitHub/GitLab/Codeberg/Bitbucket/sr.ht URLs, and optional tree/subpath. */
export function parseRepoInput(raw: string): ParsedRepo | null {
  const trimmed = raw.trim().replace(/^git\+/, '');
  if (!trimmed) return null;

  // Shorthand: owner/repo[@ref]
  if (!trimmed.includes('://') && !trimmed.includes('.') && /^[^/\s]+\/[^/\s@#]+(@[^\s#]+)?$/.test(trimmed)) {
    const [slug, ref] = trimmed.split('@');
    const repoPath = slug!.replace(/\.git$/, '');
    return {
      host: 'github.com',
      repoPath,
      displayName: repoPath,
      webUrl: `https://github.com/${repoPath}`,
      ref: ref || null,
      subpath: '',
      queryValue: ref ? `${repoPath}@${ref}` : repoPath,
    };
  }

  let normalized = trimmed;
  if (!/^https?:\/\//i.test(normalized)) {
    normalized = `https://${normalized}`;
  }

  let url: URL;
  try {
    url = new URL(normalized);
  } catch {
    return null;
  }

  const host = url.hostname.toLowerCase().replace(/^www\./, '');
  if (!ALLOWED_HOSTS.has(host)) return null;

  const segs = url.pathname.split('/').filter(Boolean);
  if (segs.length < 2) return null;

  const owner = segs[0]!;
  const repo = segs[1]!.replace(/\.git$/, '');
  if (!owner || !repo) return null;

  let ref: string | null = null;
  let subpath = '';

  if (host === 'github.com' && (segs[2] === 'tree' || segs[2] === 'blob') && segs[3]) {
    ref = decodeURIComponent(segs[3]);
    const rest = segs.slice(4).map(decodeURIComponent);
    subpath = segs[2] === 'blob' ? rest.slice(0, -1).join('/') : rest.join('/');
  } else if (host === 'gitlab.com' && segs[2] === '-' && (segs[3] === 'tree' || segs[3] === 'blob') && segs[4]) {
    ref = decodeURIComponent(segs[4]);
    const rest = segs.slice(5).map(decodeURIComponent);
    subpath = segs[3] === 'blob' ? rest.slice(0, -1).join('/') : rest.join('/');
  } else if (host === 'codeberg.org' && segs[2] === 'src' && segs[3] === 'branch' && segs[4]) {
    ref = decodeURIComponent(segs[4]);
    subpath = segs.slice(5).map(decodeURIComponent).join('/');
  }

  const repoPath = `${owner}/${repo}`;
  const displayName = subpath ? `${repoPath}/${subpath}` : host === 'github.com' ? repoPath : `${host}/${repoPath}`;
  const webUrl = `https://${host}/${repoPath}`;

  let queryValue = host === 'github.com' ? repoPath : `${host}/${repoPath}`;
  if (ref && subpath) queryValue = `${webUrl}/tree/${ref}/${subpath}`;
  else if (ref) queryValue = host === 'github.com' ? `${repoPath}@${ref}` : `${webUrl}/tree/${ref}`;
  else if (subpath) queryValue = `${webUrl}/tree/HEAD/${subpath}`;

  return { host, repoPath, displayName, webUrl, ref, subpath, queryValue };
}

function shouldSkipPath(path: string): boolean {
  const lower = path.toLowerCase();
  const parts = lower.split('/');
  const file = parts[parts.length - 1] ?? '';

  if (SKIP_FILES.has(file)) return true;
  if (file.endsWith('.min.js') || file.endsWith('.min.css') || file.endsWith('.bundle.js') || file.endsWith('.map')) {
    return true;
  }
  for (let i = 0; i < parts.length - 1; i++) {
    if (SKIP_DIRS.has(parts[i]!)) return true;
  }
  return false;
}

function isManifestOrConfig(path: string): boolean {
  const lower = path.toLowerCase();
  if (lower.startsWith('.semguard/rules/') && lower.endsWith('.dl')) return true;
  const base = lower.split('/').pop() ?? lower;
  if (MANIFEST_NAMES.has(base)) return true;
  if (base.endsWith('.csproj') || base.endsWith('.fsproj') || base.endsWith('.cabal')) return true;
  return false;
}

function priorityScore(path: string): number {
  const lower = path.toLowerCase();
  if (lower === 'semguard.toml' || lower.startsWith('.semguard/')) return 0;
  if (isManifestOrConfig(path)) return 1;
  if (lower.startsWith('src/') || lower.startsWith('lib/') || lower.startsWith('crates/') || lower.startsWith('packages/')) {
    return 2;
  }
  if (lower.startsWith('cmd/') || lower.startsWith('internal/') || lower.startsWith('app/') || !lower.includes('/')) {
    return 3;
  }
  if (
    lower.includes('/test') ||
    lower.startsWith('test') ||
    lower.includes('/fixture') ||
    lower.includes('/example') ||
    lower.includes('/bench') ||
    lower.includes('/docs/')
  ) {
    return 5;
  }
  return 4;
}

function looksBinary(data: Uint8Array): boolean {
  const sample = Math.min(data.length, 4096);
  for (let i = 0; i < sample; i++) {
    if (data[i] === 0) return true;
  }
  return false;
}

export function synthesizeConfig(packs: string[], includeStructure = true): string {
  const unique = [...new Set(includeStructure ? ['structure', ...packs] : packs)];
  const formatted = unique.map((p) => `"${p}"`).join(', ');
  return `[rules]\npacks = [${formatted}]\n`;
}

async function withRetry<T>(fn: () => Promise<{ ok: true; value: T } | { ok: false; error: { code: string; message?: string } }>): Promise<{ ok: true; value: T } | { ok: false; error: { code: string; message?: string } }> {
  const first = await fn();
  if (first.ok) return first;
  if (first.error.code === 'network' || first.error.code === 'http') {
    await new Promise((r) => setTimeout(r, 200));
    return fn();
  }
  return first;
}

function finalizeRepo(
  spec: ParsedRepo,
  ref: string,
  commit: string,
  source: 'tarball' | 'direct' | 'proxy',
  files: Record<string, string>,
  totalEntries: number,
  totalSourceEntries: number,
  fetchedFiles: number,
  skippedByCap: number,
  skippedBinaryOrLarge: number,
  t0: number,
): FetchedRepo {
  const langCounts = new Map<string, number>();
  for (const path of Object.keys(files)) {
    if (path.startsWith('.semguard/')) continue;
    const lang = detectFileLang(path);
    if (!lang || OPT_IN_LANGS.has(lang)) continue;
    langCounts.set(lang, (langCounts.get(lang) ?? 0) + 1);
  }

  const detectedLanguages = [...langCounts.entries()]
    .sort((a, b) => b[1] - a[1])
    .map(([lang]) => lang);

  const hasOwnConfig = 'semguard.toml' in files;
  if (!hasOwnConfig) {
    files['semguard.toml'] = synthesizeConfig(detectedLanguages);
  }

  return {
    spec,
    ref,
    commit,
    source,
    files,
    hasOwnConfig,
    detectedLanguages,
    totalEntries,
    totalSourceEntries,
    fetchedFiles,
    skippedByCap,
    skippedBinaryOrLarge,
    fetchMs: Math.round(performance.now() - t0),
  };
}

interface GitHubTreeItem {
  path: string;
  mode: string;
  type: 'blob' | 'tree' | 'commit';
  sha: string;
  size?: number;
}

interface GitHubTreeResponse {
  sha: string;
  tree: GitHubTreeItem[];
  truncated?: boolean;
}

function encodeRawPath(path: string): string {
  return path.split('/').map(encodeURIComponent).join('/');
}

function formatMB(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/**
 * Resolves a subpath inside a GitHub repo to its subtree SHA without a huge recursive call,
 * useful when a monorepo's root recursive tree is truncated by GitHub's 100k-entry limit.
 */
async function resolveGitHubSubtree(
  repoPath: string,
  rootSha: string,
  subpath: string,
  signal?: AbortSignal,
): Promise<string | null> {
  let sha = rootSha;
  const parts = subpath.split('/').filter(Boolean);
  for (const seg of parts) {
    const res = await fetch(`https://api.github.com/repos/${repoPath}/git/trees/${encodeURIComponent(sha)}`, {
      signal,
      headers: { Accept: 'application/vnd.github+json' },
    });
    if (!res.ok) return null;
    const data = (await res.json()) as GitHubTreeResponse;
    const hit = data.tree.find((t) => t.type === 'tree' && t.path === seg);
    if (!hit) return null;
    sha = hit.sha;
  }
  return sha;
}

/**
 * Fetches a public GitHub repository 100% directly from the browser via
 * `api.github.com` (1 CORS tree request) + `raw.githubusercontent.com` (CORS Fastly CDN,
 * parallel HTTP/2, zero Worker CPU/bandwidth). Returns `null` if we should fall back
 * to the `ply` smart-HTTP proxy (e.g. GitHub API 403/429 rate limit).
 */
async function fetchGitHubDirect(
  spec: ParsedRepo,
  onProgress: (p: RepoProgress) => void,
  signal?: AbortSignal,
): Promise<FetchedRepo | null> {
  const t0 = performance.now();
  const ref = spec.ref ?? 'HEAD';

  onProgress({
    stage: 'connect',
    message: `Connecting to ${spec.displayName}…`,
    detail: 'direct from GitHub',
  });

  const treeUrl = `https://api.github.com/repos/${spec.repoPath}/git/trees/${encodeURIComponent(ref)}?recursive=1`;
  let treeRes: Response;
  try {
    treeRes = await fetch(treeUrl, {
      signal,
      headers: { Accept: 'application/vnd.github+json' },
    });
  } catch (err) {
    if (signal?.aborted) throw err;
    return null;
  }

  if (treeRes.status === 403 || treeRes.status === 429 || treeRes.status >= 500) {
    return null;
  }
  if (treeRes.status === 404) {
    throw new Error(`Repository or ref not found: ${spec.displayName}`);
  }
  if (!treeRes.ok) {
    return null;
  }

  let data = (await treeRes.json()) as GitHubTreeResponse;
  const commitSha = data.sha || ref;
  let treeItems = data.tree ?? [];
  let pathPrefix = '';

  // If a subpath was requested and the root tree was truncated, walk directly to the subtree.
  if (spec.subpath) {
    const cleanSub = spec.subpath.replace(/^\/+|\/+$/g, '');
    const subPrefix = `${cleanSub}/`;
    const matchedInRoot = treeItems.filter((e) => e.path.startsWith(subPrefix));
    if (data.truncated && matchedInRoot.length === 0) {
      const subSha = await resolveGitHubSubtree(spec.repoPath, commitSha, cleanSub, signal);
      if (subSha) {
        const subRes = await fetch(
          `https://api.github.com/repos/${spec.repoPath}/git/trees/${encodeURIComponent(subSha)}?recursive=1`,
          { signal, headers: { Accept: 'application/vnd.github+json' } },
        );
        if (subRes.ok) {
          const subData = (await subRes.json()) as GitHubTreeResponse;
          treeItems = subData.tree ?? [];
          pathPrefix = subPrefix;
        }
      }
    } else {
      treeItems = matchedInRoot.map((e) => ({ ...e, path: e.path.slice(subPrefix.length) }));
      pathPrefix = subPrefix;
    }
  }

  const regular = treeItems.filter(
    (e) => e.type === 'blob' && (e.mode === '100644' || e.mode === '100755'),
  );

  const candidates: GitHubTreeItem[] = [];
  let skippedBinaryOrLarge = 0;

  for (const entry of regular) {
    if (shouldSkipPath(entry.path)) continue;
    const isCfg = isManifestOrConfig(entry.path);
    const lang = detectFileLang(entry.path);
    if (!isCfg && (lang === null || OPT_IN_LANGS.has(lang))) continue;
    if (typeof entry.size === 'number' && entry.size > MAX_BLOB_BYTES) {
      skippedBinaryOrLarge += 1;
      continue;
    }
    candidates.push(entry);
  }

  candidates.sort((a, b) => {
    const pa = priorityScore(a.path);
    const pb = priorityScore(b.path);
    if (pa !== pb) return pa - pb;
    return a.path.localeCompare(b.path);
  });

  const totalSourceEntries = candidates.length;
  const selected: GitHubTreeItem[] = [];
  let plannedBytes = 0;
  let skippedByCap = 0;

  for (const entry of candidates) {
    if (selected.length >= MAX_SOURCE_FILES) {
      skippedByCap += 1;
      continue;
    }
    const sz = entry.size ?? 0;
    if (plannedBytes + sz > MAX_TOTAL_BYTES) {
      skippedByCap += 1;
      continue;
    }
    plannedBytes += sz;
    selected.push(entry);
  }

  if (selected.length === 0) {
    throw new Error(`No supported source files found in ${spec.displayName} (${treeItems.length} entries checked).`);
  }

  onProgress({
    stage: 'tree',
    message: `Found ${totalSourceEntries.toLocaleString()} source files (${treeItems.length.toLocaleString()} entries)`,
    detail:
      skippedByCap > 0
        ? `Fetching top ${selected.length.toLocaleString()} files directly from GitHub…`
        : `Fetching ${selected.length.toLocaleString()} files directly from GitHub…`,
  });

  const files: Record<string, string> = {};
  const decoder = new TextDecoder('utf-8');
  let totalBytes = 0;
  let downloaded = 0;
  let completed = 0;
  let cursor = 0;
  let lastReport = 0;

  const reportProgress = (force = false) => {
    const now = performance.now();
    if (!force && now - lastReport < 80) return;
    lastReport = now;
    onProgress({
      stage: 'blobs',
      message: `Downloading source files (${completed.toLocaleString()}/${selected.length.toLocaleString()} · ${formatMB(totalBytes)})…`,
      detail: `${spec.displayName} @ ${commitSha.slice(0, 7)} · direct from GitHub`,
    });
  };

  const worker = async () => {
    while (true) {
      if (signal?.aborted) return;
      const idx = cursor++;
      if (idx >= selected.length) return;
      const entry = selected[idx]!;
      const rawPath = `${pathPrefix}${entry.path}`;
      const rawUrl = `https://raw.githubusercontent.com/${spec.repoPath}/${encodeURIComponent(commitSha)}/${encodeRawPath(rawPath)}`;

      let buf: Uint8Array | null = null;
      for (let attempt = 0; attempt < 2; attempt++) {
        try {
          const res = await fetch(rawUrl, { signal });
          if (!res.ok) {
            if (res.status >= 500 && attempt === 0) {
              await new Promise((r) => setTimeout(r, 150));
              continue;
            }
            break;
          }
          buf = new Uint8Array(await res.arrayBuffer());
          break;
        } catch (err) {
          if (signal?.aborted) throw err;
          if (attempt === 0) await new Promise((r) => setTimeout(r, 150));
        }
      }

      completed += 1;
      if (buf) {
        if (buf.byteLength > MAX_BLOB_BYTES || looksBinary(buf) || totalBytes + buf.byteLength > MAX_TOTAL_BYTES) {
          skippedBinaryOrLarge += 1;
        } else {
          files[entry.path] = decoder.decode(buf);
          totalBytes += buf.byteLength;
          downloaded += 1;
        }
      }
      reportProgress();
    }
  };

  const poolSize = Math.min(RAW_CONCURRENCY, selected.length);
  await Promise.all(Array.from({ length: poolSize }, () => worker()));
  if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');
  reportProgress(true);

  return finalizeRepo(
    spec,
    ref,
    commitSha,
    'direct',
    files,
    treeItems.length,
    totalSourceEntries,
    downloaded,
    skippedByCap,
    skippedBinaryOrLarge,
    t0,
  );
}

const TARBALL_HOSTS = new Set(['github.com', 'codeberg.org', 'gitlab.com']);

/**
 * Downloads a single `.tar.gz` archive stream, decompresses it in the browser via native
 * `DecompressionStream("gzip")`, and unpacks only supported source files on the fly —
 * discarding binaries, vendored directories, and files outside `spec.subpath` without
 * allocating them in memory.
 */
async function fetchTarball(
  spec: ParsedRepo,
  origin: string,
  onProgress: (p: RepoProgress) => void,
  signal?: AbortSignal,
): Promise<FetchedRepo | null> {
  const t0 = performance.now();
  const ref = spec.ref ?? 'HEAD';
  const tarballUrl = `${origin}/api/tarball/${spec.host}/${spec.repoPath}?ref=${encodeURIComponent(ref)}`;

  onProgress({
    stage: 'connect',
    message: `Streaming ${spec.displayName}…`,
    detail: `tar.gz archive (${ref})`,
  });

  let res: Response;
  try {
    res = await fetch(tarballUrl, { signal });
  } catch (err) {
    if (signal?.aborted) throw err;
    return null;
  }

  if (res.status === 404) {
    throw new Error(`Repository or ref not found: ${spec.displayName}`);
  }
  if (!res.ok || !res.body) {
    return null;
  }

  const cleanSub = spec.subpath.replace(/^\/+|\/+$/g, '');
  const subPrefix = cleanSub ? `${cleanSub}/` : '';

  let compressedBytes = 0;
  let totalEntries = 0;
  let totalSourceEntries = 0;
  let fetchedFiles = 0;
  let totalBytes = 0;
  let skippedByCap = 0;
  let skippedBinaryOrLarge = 0;
  let commitSha = ref;
  let lastReport = 0;
  const files: Record<string, string> = {};
  const decoder = new TextDecoder('utf-8');

  const report = (force = false) => {
    const now = performance.now();
    if (!force && now - lastReport < 80) return;
    lastReport = now;
    onProgress({
      stage: 'blobs',
      message: `Unpacking ${spec.displayName} (${fetchedFiles.toLocaleString()} files · ${formatMB(compressedBytes)} gz)…`,
      detail: commitSha !== ref ? `${commitSha.slice(0, 7)} · streaming tar.gz` : `${ref} · streaming tar.gz`,
    });
  };

  const counter = new TransformStream<Uint8Array<ArrayBuffer>, Uint8Array<ArrayBuffer>>({
    transform(chunk, controller) {
      compressedBytes += chunk.byteLength;
      report();
      controller.enqueue(chunk);
    },
  });

  const tarByteStream = res.body.pipeThrough(counter).pipeThrough(new DecompressionStream('gzip'));

  const stripSub = (path: string): string | null => {
    if (!subPrefix) return path;
    if (!path.startsWith(subPrefix)) return null;
    return path.slice(subPrefix.length);
  };

  await untarStream(tarByteStream, {
    onCommit(sha) {
      commitSha = sha;
    },
    onAnyEntry(rawPath) {
      if (stripSub(rawPath) !== null) totalEntries += 1;
    },
    shouldRead(rawPath, size) {
      const rel = stripSub(rawPath);
      if (!rel || shouldSkipPath(rel)) return false;
      const isCfg = isManifestOrConfig(rel);
      const lang = detectFileLang(rel);
      if (!isCfg && (lang === null || OPT_IN_LANGS.has(lang))) return false;
      totalSourceEntries += 1;
      if (size > MAX_BLOB_BYTES) {
        skippedBinaryOrLarge += 1;
        return false;
      }
      if (fetchedFiles >= MAX_SOURCE_FILES || totalBytes + size > MAX_TOTAL_BYTES) {
        skippedByCap += 1;
        return false;
      }
      return true;
    },
    onFile(rawPath, data) {
      const rel = stripSub(rawPath);
      if (!rel) return true;
      if (looksBinary(data)) {
        skippedBinaryOrLarge += 1;
        return true;
      }
      files[rel] = decoder.decode(data);
      totalBytes += data.byteLength;
      fetchedFiles += 1;
      report();
      return fetchedFiles < MAX_SOURCE_FILES && totalBytes < MAX_TOTAL_BYTES;
    },
  });

  if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');
  report(true);

  if (fetchedFiles === 0) {
    throw new Error(`No supported source files found in ${spec.displayName} (${totalEntries} entries checked).`);
  }

  return finalizeRepo(
    spec,
    ref,
    commitSha,
    'tarball',
    files,
    totalEntries,
    totalSourceEntries,
    fetchedFiles,
    skippedByCap,
    skippedBinaryOrLarge,
    t0,
  );
}

/**
 * Fetches a public Git repository into an in-memory file map.
 * Streams a single `.tar.gz` archive (unpacking in-browser via `DecompressionStream("gzip")`)
 * for GitHub/GitLab/Codeberg, falling back to direct GitHub raw fetch or `ply` smart-HTTP v2.
 */
export async function fetchRepoWithPly(
  spec: ParsedRepo,
  origin: string,
  onProgress: (p: RepoProgress) => void,
  signal?: AbortSignal,
): Promise<FetchedRepo> {
  if (TARBALL_HOSTS.has(spec.host)) {
    const fromTar = await fetchTarball(spec, origin, onProgress, signal);
    if (fromTar) return fromTar;
  }
  if (spec.host === 'github.com') {
    const direct = await fetchGitHubDirect(spec, onProgress, signal);
    if (direct) return direct;
  }

  const t0 = performance.now();
  const proxyUrl = `${origin}/api/git/${spec.host}/${spec.repoPath}.git`;

  onProgress({
    stage: 'connect',
    message: `Connecting to ${spec.displayName}…`,
    detail: 'git smart-HTTP v2 (blob:none)',
  });

  const treeRes = await withRetry(() => checkoutTree(proxyUrl, { ref: spec.ref, path: spec.subpath }, { signal }));
  if (!treeRes.ok) {
    const msg = treeRes.error.message || treeRes.error.code;
    throw new Error(`Could not read ${spec.displayName}: ${msg}`);
  }

  const { ref, commit, entries } = treeRes.value;
  const regular = entries.filter((e) => e.mode === '100644' || e.mode === '100755');

  const candidates: CheckoutEntry[] = [];
  for (const entry of regular) {
    if (shouldSkipPath(entry.path)) continue;
    const isCfg = isManifestOrConfig(entry.path);
    const lang = detectFileLang(entry.path);
    if (isCfg || (lang !== null && !OPT_IN_LANGS.has(lang))) {
      candidates.push(entry);
    }
  }

  // Sort by priority so manifests & main source files are always included first.
  candidates.sort((a, b) => {
    const pa = priorityScore(a.path);
    const pb = priorityScore(b.path);
    if (pa !== pb) return pa - pb;
    return a.path.localeCompare(b.path);
  });

  const totalSourceEntries = candidates.length;
  const selected = candidates.slice(0, MAX_SOURCE_FILES);
  const skippedByCap = Math.max(0, totalSourceEntries - selected.length);

  if (selected.length === 0) {
    throw new Error(`No supported source files found in ${spec.displayName} (${entries.length} entries checked).`);
  }

  onProgress({
    stage: 'tree',
    message: `Found ${totalSourceEntries.toLocaleString()} source files (${entries.length.toLocaleString()} total)`,
    detail: skippedByCap > 0 ? `Fetching top ${selected.length.toLocaleString()} files…` : `Fetching ${selected.length.toLocaleString()} blobs…`,
  });

  // Deduplicate OIDs before fetching blobs in batches.
  const byOid = new Map<string, CheckoutEntry[]>();
  for (const e of selected) {
    const list = byOid.get(e.oid) ?? [];
    list.push(e);
    byOid.set(e.oid, list);
  }
  const uniqueOids = [...byOid.keys()];

  const files: Record<string, string> = {};
  const decoder = new TextDecoder('utf-8');
  let totalBytes = 0;
  let skippedBinaryOrLarge = 0;
  let downloaded = 0;

  for (let i = 0; i < uniqueOids.length; i += BLOB_BATCH_SIZE) {
    const batch = uniqueOids.slice(i, i + BLOB_BATCH_SIZE);
    onProgress({
      stage: 'blobs',
      message: `Downloading source files (${Math.min(i + batch.length, uniqueOids.length).toLocaleString()}/${uniqueOids.length.toLocaleString()} · ${formatMB(totalBytes)})…`,
      detail: `${spec.displayName} @ ${commit.slice(0, 7)}`,
    });

    const packRes = await withRetry(() =>
      operation('fetch', proxyUrl, { signal }, async ({ t, outcome }) => {
        const got = await fetchPack(t, { wants: batch });
        if (!got.ok) return got;
        return outcome('ok', got.value);
      }),
    );

    if (!packRes.ok) {
      throw new Error(`Failed downloading blobs: ${packRes.error.message || packRes.error.code}`);
    }

    const objects = packRes.value.objects;
    if (!objects) continue;

    for (const oid of batch) {
      const obj = objects.get(oid);
      if (!obj) continue;
      if (obj.data.byteLength > MAX_BLOB_BYTES || looksBinary(obj.data)) {
        skippedBinaryOrLarge += byOid.get(oid)?.length ?? 1;
        continue;
      }
      if (totalBytes + obj.data.byteLength > MAX_TOTAL_BYTES) {
        skippedBinaryOrLarge += byOid.get(oid)?.length ?? 1;
        continue;
      }
      const text = decoder.decode(obj.data);
      totalBytes += obj.data.byteLength;
      for (const entry of byOid.get(oid) ?? []) {
        files[entry.path] = text;
        downloaded += 1;
      }
    }
  }

  return finalizeRepo(
    spec,
    ref,
    commit,
    'proxy',
    files,
    entries.length,
    totalSourceEntries,
    downloaded,
    skippedByCap,
    skippedBinaryOrLarge,
    t0,
  );
}
