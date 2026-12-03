/**
 * In-browser Git repository fetcher powered by `ply` (smart-HTTP protocol v2).
 * Uses `blob:none` tree-first checkout so binaries, images, lockfiles, and vendored
 * directories are skipped before a single blob is downloaded over the wire.
 */
import { operation } from 'ply';
import { checkoutTree, type CheckoutEntry } from 'ply/checkout';
import { fetchPack } from 'ply/client';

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

const MAX_SOURCE_FILES = 250;
const MAX_BLOB_BYTES = 256 * 1024;
const MAX_TOTAL_BYTES = 10 * 1024 * 1024;
const BLOB_BATCH_SIZE = 150;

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

/**
 * Fetches a public Git repository into an in-memory file map using `ply` smart-HTTP v2.
 */
export async function fetchRepoWithPly(
  spec: ParsedRepo,
  origin: string,
  onProgress: (p: RepoProgress) => void,
  signal?: AbortSignal,
): Promise<FetchedRepo> {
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
    message: `Found ${totalSourceEntries} source files (${entries.length} total)`,
    detail: skippedByCap > 0 ? `Fetching top ${selected.length} files…` : `Fetching ${selected.length} blobs…`,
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
      message: `Downloading source files (${Math.min(i + batch.length, uniqueOids.length)}/${uniqueOids.length})…`,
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

  // Count languages across fetched files (skipping opt-in data formats & .semguard/*.dl).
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
    files,
    hasOwnConfig,
    detectedLanguages,
    totalEntries: entries.length,
    totalSourceEntries,
    fetchedFiles: downloaded,
    skippedByCap,
    skippedBinaryOrLarge,
    fetchMs: Math.round(performance.now() - t0),
  };
}
