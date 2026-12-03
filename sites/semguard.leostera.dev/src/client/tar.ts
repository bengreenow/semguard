/**
 * Zero-dependency streaming POSIX/USTAR/PAX/GNU tar reader for the browser.
 * Designed to pair with `response.body.pipeThrough(new DecompressionStream('gzip'))`:
 * skipped entries (binaries, vendored dirs, oversized blobs) are discarded directly
 * from the stream without allocating file buffers or decoding strings.
 */

export interface TarStreamOptions {
  /** Called for PAX global `comment` (git archive puts the 40-char commit SHA here). */
  onCommit?: (sha: string) => void;
  /** Return `true` to buffer and pass this regular file to `onFile`; `false` to skip without allocating. */
  shouldRead: (path: string, size: number) => boolean;
  /** Called with the buffered bytes of each accepted file. Return `false` to stop streaming early. */
  onFile: (path: string, data: Uint8Array) => boolean | void;
  /** Called for every regular file encountered (accepted or skipped). */
  onAnyEntry?: (path: string, size: number) => void;
}

const dec = new TextDecoder('utf-8');

function readCString(buf: Uint8Array, offset: number, length: number): string {
  let end = offset;
  const max = offset + length;
  while (end < max && buf[end] !== 0) end++;
  return dec.decode(buf.subarray(offset, end));
}

function readOctal(buf: Uint8Array, offset: number, length: number): number {
  // Handle GNU base-256 binary size encoding (high bit set on first byte).
  if ((buf[offset]! & 0x80) !== 0) {
    let val = buf[offset]! & 0x7f;
    for (let i = 1; i < length; i++) {
      val = val * 256 + buf[offset + i]!;
    }
    return val;
  }
  const s = readCString(buf, offset, length).trim();
  if (!s) return 0;
  const n = parseInt(s, 8);
  return Number.isFinite(n) ? n : 0;
}

function isZeroBlock(buf: Uint8Array): boolean {
  for (let i = 0; i < 512; i++) {
    if (buf[i] !== 0) return false;
  }
  return true;
}

function parsePaxRecords(data: Uint8Array): Record<string, string> {
  const out: Record<string, string> = {};
  const text = dec.decode(data);
  let pos = 0;
  while (pos < text.length) {
    const sp = text.indexOf(' ', pos);
    if (sp === -1) break;
    const recLen = parseInt(text.slice(pos, sp), 10);
    if (!Number.isFinite(recLen) || recLen <= 0) break;
    const eq = text.indexOf('=', sp + 1);
    const recEnd = pos + recLen;
    if (eq !== -1 && eq < recEnd) {
      const key = text.slice(sp + 1, eq);
      const val = text.slice(eq + 1, recEnd - (text[recEnd - 1] === '\n' ? 1 : 0));
      out[key] = val;
    }
    pos = recEnd;
  }
  return out;
}

/**
 * Strips the single leading archive directory (e.g. `codex-main/src/lib.rs` -> `src/lib.rs`)
 * and normalizes leading `./`.
 */
export function stripTarRoot(rawPath: string): string {
  const cleaned = rawPath.replace(/^\.\//, '').replace(/^\/+/, '');
  const slash = cleaned.indexOf('/');
  if (slash === -1) return '';
  return cleaned.slice(slash + 1);
}

/**
 * Consumes a decompressed tar `ReadableStream<Uint8Array>` chunk by chunk.
 */
export async function untarStream(
  stream: ReadableStream<Uint8Array>,
  opts: TarStreamOptions,
): Promise<void> {
  const reader = stream.getReader();

  // State machine over the continuous tar byte stream.
  type Mode = 'header' | 'read' | 'skip' | 'pad';
  let mode: Mode = 'header';
  const headerBuf = new Uint8Array(512);
  let headerPos = 0;

  let currentKind: 'file' | 'pax-global' | 'pax-next' | 'gnu-longname' = 'file';
  let currentPath = '';
  let fileBuf: Uint8Array | null = null;
  let filePos = 0;
  let remaining = 0;
  let padBytes = 0;

  let paxNextPath: string | null = null;
  let paxNextSize: number | null = null;
  let gnuLongName: string | null = null;
  let stopped = false;

  const finishPayload = () => {
    if (currentKind === 'pax-global' && fileBuf) {
      const rec = parsePaxRecords(fileBuf);
      if (rec.comment && /^[0-9a-f]{40}$/i.test(rec.comment.trim())) {
        opts.onCommit?.(rec.comment.trim());
      }
    } else if (currentKind === 'pax-next' && fileBuf) {
      const rec = parsePaxRecords(fileBuf);
      if (rec.path) paxNextPath = rec.path;
      if (rec.size) {
        const parsed = parseInt(rec.size, 10);
        if (Number.isFinite(parsed)) paxNextSize = parsed;
      }
    } else if (currentKind === 'gnu-longname' && fileBuf) {
      gnuLongName = readCString(fileBuf, 0, fileBuf.length);
    } else if (currentKind === 'file' && fileBuf) {
      const cont = opts.onFile(currentPath, fileBuf);
      if (cont === false) stopped = true;
    }
    fileBuf = null;
    filePos = 0;
  };

  try {
    while (!stopped) {
      const { value: chunk, done } = await reader.read();
      if (done) break;
      if (!chunk || chunk.byteLength === 0) continue;

      let offset = 0;
      const len = chunk.byteLength;

      while (offset < len && !stopped) {
        if (mode === 'header') {
          const need = 512 - headerPos;
          const take = Math.min(need, len - offset);
          headerBuf.set(chunk.subarray(offset, offset + take), headerPos);
          headerPos += take;
          offset += take;
          if (headerPos < 512) break;

          headerPos = 0;
          if (isZeroBlock(headerBuf)) {
            // End-of-archive marker (two 512-byte zero blocks).
            continue;
          }

          const typeFlag = headerBuf[156]!;
          const rawName = readCString(headerBuf, 0, 100);
          const prefix = readCString(headerBuf, 345, 155);
          let fullName = prefix ? `${prefix}/${rawName}` : rawName;
          let size = readOctal(headerBuf, 124, 12);

          if (gnuLongName !== null) {
            fullName = gnuLongName;
            gnuLongName = null;
          }
          if (paxNextPath !== null) {
            fullName = paxNextPath;
            paxNextPath = null;
          }
          if (paxNextSize !== null) {
            size = paxNextSize;
            paxNextSize = null;
          }

          padBytes = (512 - (size % 512)) % 512;

          // 'g' (103) = PAX global header, 'x' (120) = PAX extended header, 'L' (76) = GNU LongLink
          if (typeFlag === 103 || typeFlag === 120 || typeFlag === 76) {
            currentKind = typeFlag === 103 ? 'pax-global' : typeFlag === 120 ? 'pax-next' : 'gnu-longname';
            if (size === 0) {
              mode = 'header';
            } else if (size <= 256 * 1024) {
              fileBuf = new Uint8Array(size);
              filePos = 0;
              remaining = size;
              mode = 'read';
            } else {
              remaining = size + padBytes;
              padBytes = 0;
              mode = 'skip';
            }
            continue;
          }

          // Regular file: typeflag '0' (48) or NUL (0). Everything else (dirs, symlinks) is skipped.
          const isRegularFile = typeFlag === 48 || typeFlag === 0;
          if (!isRegularFile) {
            if (size > 0) {
              remaining = size + padBytes;
              padBytes = 0;
              mode = 'skip';
            }
            continue;
          }

          const relPath = stripTarRoot(fullName);
          if (relPath) opts.onAnyEntry?.(relPath, size);

          if (relPath && opts.shouldRead(relPath, size)) {
            currentKind = 'file';
            currentPath = relPath;
            if (size === 0) {
              const cont = opts.onFile(relPath, new Uint8Array(0));
              if (cont === false) stopped = true;
              mode = 'header';
            } else {
              fileBuf = new Uint8Array(size);
              filePos = 0;
              remaining = size;
              mode = 'read';
            }
          } else if (size > 0) {
            remaining = size + padBytes;
            padBytes = 0;
            mode = 'skip';
          }
        } else if (mode === 'read') {
          const take = Math.min(remaining, len - offset);
          fileBuf!.set(chunk.subarray(offset, offset + take), filePos);
          filePos += take;
          remaining -= take;
          offset += take;
          if (remaining === 0) {
            finishPayload();
            mode = padBytes > 0 ? 'pad' : 'header';
          }
        } else if (mode === 'skip') {
          const take = Math.min(remaining, len - offset);
          remaining -= take;
          offset += take;
          if (remaining === 0) mode = 'header';
        } else if (mode === 'pad') {
          const take = Math.min(padBytes, len - offset);
          padBytes -= take;
          offset += take;
          if (padBytes === 0) mode = 'header';
        }
      }
    }
  } finally {
    if (stopped) {
      await reader.cancel().catch(() => {});
    }
    reader.releaseLock();
  }
}
