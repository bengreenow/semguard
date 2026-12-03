/**
 * Strict, read-only Git smart-HTTP proxy for `/api/git/<host>/<repo>/{info/refs,git-upload-pack}`.
 * Allows browser-side `ply` checkouts against public Git hosts without CORS failures,
 * while blocking SSRF, writes (`git-receive-pack`), and private-host access.
 */

export const ALLOWED_GIT_HOSTS = new Set([
  'github.com',
  'gitlab.com',
  'codeberg.org',
  'bitbucket.org',
  'git.sr.ht',
  'gitea.com',
]);

const MAX_UPLOAD_PACK_REQUEST_BYTES = 4 * 1024 * 1024; // 4 MiB wants-list cap

export interface GitProxyTarget {
  upstreamUrl: string;
  host: string;
  endpoint: 'info/refs' | 'git-upload-pack';
}

export type ParseProxyResult =
  | { ok: true; target: GitProxyTarget }
  | { ok: false; status: number; message: string };

/**
 * Validates and resolves a `/api/git/...` request to its upstream HTTPS git smart-HTTP URL.
 * Pure function so it can be thoroughly unit tested without hitting the network.
 */
export function parseGitProxyTarget(request: Request): ParseProxyResult {
  const url = new URL(request.url);
  if (!url.pathname.startsWith('/api/git/')) {
    return { ok: false, status: 404, message: 'Not found' };
  }

  const rest = url.pathname.slice('/api/git/'.length);
  const firstSlash = rest.indexOf('/');
  if (firstSlash <= 0) {
    return { ok: false, status: 400, message: 'Missing git host or repository path' };
  }

  const host = rest.slice(0, firstSlash).toLowerCase();
  if (!ALLOWED_GIT_HOSTS.has(host)) {
    return { ok: false, status: 403, message: `Git host not allowed: ${host}` };
  }

  const remainder = rest.slice(firstSlash + 1);
  if (!remainder || remainder.includes('..') || remainder.includes('@') || /[\x00-\x1f\x7f]/.test(remainder)) {
    return { ok: false, status: 400, message: 'Invalid repository path' };
  }

  if (remainder.endsWith('/info/refs')) {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return { ok: false, status: 405, message: 'info/refs only supports GET/HEAD' };
    }
    const service = url.searchParams.get('service');
    if (service !== 'git-upload-pack') {
      return { ok: false, status: 403, message: 'Only read-only git-upload-pack is allowed' };
    }
    const repoPath = remainder.slice(0, -'/info/refs'.length);
    if (!isValidRepoPath(repoPath)) {
      return { ok: false, status: 400, message: 'Invalid repository path' };
    }
    return {
      ok: true,
      target: {
        host,
        endpoint: 'info/refs',
        upstreamUrl: `https://${host}/${repoPath}/info/refs?service=git-upload-pack`,
      },
    };
  }

  if (remainder.endsWith('/git-upload-pack')) {
    if (request.method !== 'POST') {
      return { ok: false, status: 405, message: 'git-upload-pack requires POST' };
    }
    const repoPath = remainder.slice(0, -'/git-upload-pack'.length);
    if (!isValidRepoPath(repoPath)) {
      return { ok: false, status: 400, message: 'Invalid repository path' };
    }
    return {
      ok: true,
      target: {
        host,
        endpoint: 'git-upload-pack',
        upstreamUrl: `https://${host}/${repoPath}/git-upload-pack`,
      },
    };
  }

  return { ok: false, status: 403, message: 'Only read-only git smart-HTTP endpoints are allowed' };
}

function isValidRepoPath(repoPath: string): boolean {
  const segs = repoPath.split('/').filter(Boolean);
  if (segs.length < 2 || segs.length > 6) return false;
  return segs.every((s) => /^[a-zA-Z0-9._~-]+$/.test(s) && s !== '.' && s !== '..');
}

/** Proxies a validated read-only Git smart-HTTP request upstream. */
export async function handleGitProxy(request: Request): Promise<Response> {
  const parsed = parseGitProxyTarget(request);
  if (!parsed.ok) {
    return new Response(parsed.message, {
      status: parsed.status,
      headers: {
        'content-type': 'text/plain; charset=utf-8',
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
      },
    });
  }

  const { target } = parsed;
  const headers = new Headers();
  headers.set('user-agent', 'git/2.45.0 (semguard-playground)');

  const gitProtocol = request.headers.get('git-protocol');
  if (gitProtocol) headers.set('git-protocol', gitProtocol);

  const accept = request.headers.get('accept');
  if (accept) headers.set('accept', accept);

  let body: ArrayBuffer | null = null;
  if (target.endpoint === 'git-upload-pack') {
    const contentLength = Number(request.headers.get('content-length') ?? '0');
    if (contentLength > MAX_UPLOAD_PACK_REQUEST_BYTES) {
      return new Response('Request too large', { status: 413 });
    }
    const contentType = request.headers.get('content-type') ?? 'application/x-git-upload-pack-request';
    headers.set('content-type', contentType);
    const buf = await request.arrayBuffer();
    if (buf.byteLength > MAX_UPLOAD_PACK_REQUEST_BYTES) {
      return new Response('Request too large', { status: 413 });
    }
    body = buf;
  }

  const upstream = await fetch(target.upstreamUrl, {
    method: request.method,
    headers,
    body,
    redirect: 'follow',
  });

  const outHeaders = new Headers();
  const upstreamType = upstream.headers.get('content-type');
  if (upstreamType) outHeaders.set('content-type', upstreamType);
  outHeaders.set('cache-control', 'no-store');
  outHeaders.set('x-content-type-options', 'nosniff');

  return new Response(upstream.body, {
    status: upstream.status,
    statusText: upstream.statusText,
    headers: outHeaders,
  });
}

export interface TarballProxyTarget {
  upstreamUrl: string;
  host: string;
}

export type ParseTarballResult =
  | { ok: true; target: TarballProxyTarget }
  | { ok: false; status: number; message: string };

function encodeRefPath(ref: string): string {
  return ref.split('/').map(encodeURIComponent).join('/');
}

function isValidRef(ref: string): boolean {
  if (!ref || ref.length > 200) return false;
  if (ref.includes('..') || ref.includes('@') || ref.startsWith('/') || ref.endsWith('/')) return false;
  if (/[\x00-\x1f\x7f\s\\]/.test(ref)) return false;
  return /^[a-zA-Z0-9._\/~+-]+$/.test(ref);
}

/**
 * Validates and resolves `/api/tarball/<host>/<owner>/<repo>?ref=<ref>` to a read-only
 * upstream `.tar.gz` archive URL (zero-copy streamed through the Worker so browser
 * `DecompressionStream("gzip")` can unpack an entire repo in a single HTTP request).
 */
export function parseTarballProxyTarget(request: Request): ParseTarballResult {
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return { ok: false, status: 405, message: 'Tarball endpoint only supports GET/HEAD' };
  }
  const url = new URL(request.url);
  if (!url.pathname.startsWith('/api/tarball/')) {
    return { ok: false, status: 404, message: 'Not found' };
  }
  const rest = url.pathname.slice('/api/tarball/'.length);
  const firstSlash = rest.indexOf('/');
  if (firstSlash <= 0) {
    return { ok: false, status: 400, message: 'Missing host or repository path' };
  }
  const host = rest.slice(0, firstSlash).toLowerCase();
  const repoPath = rest.slice(firstSlash + 1).replace(/\.git$/, '');
  if (!repoPath || repoPath.includes('..') || repoPath.includes('@') || !isValidRepoPath(repoPath)) {
    return { ok: false, status: 400, message: 'Invalid repository path' };
  }
  const ref = url.searchParams.get('ref')?.trim() || 'HEAD';
  if (!isValidRef(ref)) {
    return { ok: false, status: 400, message: 'Invalid git ref' };
  }

  const segs = repoPath.split('/');
  if (host === 'github.com') {
    if (segs.length !== 2) return { ok: false, status: 400, message: 'Invalid GitHub repository path' };
    return {
      ok: true,
      target: {
        host,
        upstreamUrl: `https://codeload.github.com/${repoPath}/tar.gz/${encodeRefPath(ref)}`,
      },
    };
  }
  if (host === 'codeberg.org') {
    if (segs.length !== 2) return { ok: false, status: 400, message: 'Invalid Codeberg repository path' };
    return {
      ok: true,
      target: {
        host,
        upstreamUrl: `https://codeberg.org/${repoPath}/archive/${encodeRefPath(ref)}.tar.gz`,
      },
    };
  }
  if (host === 'gitlab.com') {
    const repoName = segs[segs.length - 1]!;
    const safeRef = ref.replaceAll('/', '-');
    return {
      ok: true,
      target: {
        host,
        upstreamUrl: `https://gitlab.com/${repoPath}/-/archive/${encodeRefPath(ref)}/${encodeURIComponent(`${repoName}-${safeRef}`)}.tar.gz`,
      },
    };
  }
  return { ok: false, status: 403, message: `Tarball streaming not supported for host: ${host}` };
}

/** Zero-copy streaming passthrough for a public repo `.tar.gz` archive (edge-cached 5m). */
export async function handleTarballProxy(request: Request): Promise<Response> {
  const parsed = parseTarballProxyTarget(request);
  if (!parsed.ok) {
    return new Response(parsed.message, {
      status: parsed.status,
      headers: {
        'content-type': 'text/plain; charset=utf-8',
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
      },
    });
  }

  const upstream = await fetch(parsed.target.upstreamUrl, {
    method: request.method,
    headers: { 'user-agent': 'semguard-playground/1.0' },
    redirect: 'follow',
    cf: { cacheTtl: 300, cacheEverything: true },
  } as RequestInit);

  const outHeaders = new Headers();
  outHeaders.set('content-type', upstream.headers.get('content-type') ?? 'application/gzip');
  const cl = upstream.headers.get('content-length');
  if (cl) outHeaders.set('content-length', cl);
  outHeaders.set('cache-control', upstream.ok ? 'public, max-age=300' : 'no-store');
  outHeaders.set('x-content-type-options', 'nosniff');

  return new Response(upstream.body, {
    status: upstream.status,
    statusText: upstream.statusText,
    headers: outHeaders,
  });
}
