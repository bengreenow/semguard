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
