/**
 * Minimal in-memory WASI Preview 1 Virtual Filesystem for semguard's WASM playground.
 * Mounts an in-memory file map at `/project` so semguard-check runs unmodified in the browser.
 */

const ESUCCESS = 0;
const EBADF = 8;
const EINVAL = 28;
const ENOENT = 44;
const ENOTDIR = 54;
const ENOSYS = 52;

const FILETYPE_DIRECTORY = 3;
const FILETYPE_REGULAR_FILE = 4;
const OFLAGS_DIRECTORY = 2;

const enc = new TextEncoder();
const dec = new TextDecoder();

function normPath(base, rel) {
  const raw = rel.startsWith('/') ? rel : `${base === '/' ? '' : base}/${rel}`;
  const out = [];
  for (const part of raw.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') out.pop();
    else out.push(part);
  }
  return '/' + out.join('/');
}

export class VirtualFS {
  constructor() {
    /** @type {Map<string, Uint8Array>} */
    this.files = new Map();
    /** @type {Set<string>} */
    this.dirs = new Set(['/', '/project']);
    /** @type {Map<string, Array<{ name: string, isDir: boolean }>>} */
    this.dirChildren = new Map();
    this.mtimeNs = BigInt(Date.now()) * 1_000_000n;
  }

  /** Replace all files under `/project` with `{ [relativePath]: string }`. */
  setProjectFiles(fileMap) {
    this.files.clear();
    this.dirs.clear();
    this.dirChildren.clear();
    this.dirs.add('/');
    this.dirs.add('/project');
    this.mtimeNs = BigInt(Date.now()) * 1_000_000n;
    /** @type {Map<string, Map<string, boolean>>} */
    const index = new Map();
    const addChild = (parentDir, name, isDir) => {
      let m = index.get(parentDir);
      if (!m) {
        m = new Map();
        index.set(parentDir, m);
      }
      if (!m.has(name) || isDir) m.set(name, isDir);
    };
    addChild('/', 'project', true);
    for (const [rel, content] of Object.entries(fileMap)) {
      const full = normPath('/project', rel);
      this.files.set(full, typeof content === 'string' ? enc.encode(content) : content);
      const lastSlash = full.lastIndexOf('/');
      const fileName = full.slice(lastSlash + 1);
      let dir = full.slice(0, lastSlash) || '/';
      addChild(dir, fileName, false);
      while (dir && !this.dirs.has(dir)) {
        this.dirs.add(dir);
        const slash = dir.lastIndexOf('/');
        const parentDir = dir.slice(0, slash) || '/';
        const dirName = dir.slice(slash + 1);
        if (dirName) addChild(parentDir, dirName, true);
        dir = dir === '/' ? '' : parentDir;
      }
    }
    for (const [dirPath, m] of index) {
      const sorted = [...m.entries()]
        .sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))
        .map(([name, isDir]) => ({ name, isDir }));
      this.dirChildren.set(dirPath, sorted);
    }
  }

  /** List direct children of directory `dirPath`: `{ name, isDir }[]` in O(1). */
  childrenOf(dirPath) {
    return this.dirChildren.get(dirPath) ?? [];
  }

  stat(path) {
    if (this.files.has(path)) {
      return { filetype: FILETYPE_REGULAR_FILE, size: BigInt(this.files.get(path).length) };
    }
    if (this.dirs.has(path)) {
      return { filetype: FILETYPE_DIRECTORY, size: 0n };
    }
    return null;
  }
}

function writeFilestat(dv, ptr, filetype, size, mtimeNs, ino) {
  dv.setBigUint64(ptr + 0, 1n, true); // dev
  dv.setBigUint64(ptr + 8, BigInt(ino), true); // ino
  dv.setUint8(ptr + 16, filetype);
  dv.setBigUint64(ptr + 24, 1n, true); // nlink
  dv.setBigUint64(ptr + 32, size, true);
  dv.setBigUint64(ptr + 40, mtimeNs, true); // atim
  dv.setBigUint64(ptr + 48, mtimeNs, true); // mtim
  dv.setBigUint64(ptr + 56, mtimeNs, true); // ctim
}

function hashIno(path) {
  let h = 2166136261;
  for (let i = 0; i < path.length; i++) {
    h ^= path.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) + 1;
}

/**
 * Instantiate a semguard WASM module with an in-memory WASI filesystem.
 * @param {ArrayBuffer | Uint8Array | WebAssembly.Module} source
 * @returns {Promise<{ vfs: VirtualFS, check: (files: Record<string, string>) => any, packs: () => any }>}
 */
export async function loadSemguardWasm(source) {
  const vfs = new VirtualFS();
  /** @type {WebAssembly.Memory} */
  let memory;
  const fds = new Map();
  fds.set(3, { path: '/', isDir: true, offset: 0, prestat: true });
  let nextFd = 4;

  const dv = () => new DataView(memory.buffer);
  const u8 = () => new Uint8Array(memory.buffer);

  const wasi = {
    random_get(buf, len) {
      const slice = u8().subarray(buf, buf + len);
      if (typeof crypto !== 'undefined' && crypto.getRandomValues) {
        crypto.getRandomValues(slice);
      } else {
        for (let i = 0; i < len; i++) slice[i] = (Math.random() * 256) | 0;
      }
      return ESUCCESS;
    },
    environ_sizes_get(countPtr, bufSizePtr) {
      dv().setUint32(countPtr, 0, true);
      dv().setUint32(bufSizePtr, 0, true);
      return ESUCCESS;
    },
    environ_get() {
      return ESUCCESS;
    },
    clock_time_get(_id, _prec, outPtr) {
      const ms = typeof performance !== 'undefined' ? performance.now() : Date.now();
      dv().setBigUint64(outPtr, BigInt(Math.floor(ms * 1_000_000)), true);
      return ESUCCESS;
    },
    sched_yield() {
      return ESUCCESS;
    },
    proc_exit(code) {
      throw new Error(`WASM proc_exit(${code})`);
    },
    fd_prestat_get(fd, outPtr) {
      const entry = fds.get(fd);
      if (!entry || !entry.prestat) return EBADF;
      dv().setUint8(outPtr, 0); // PREOPENTYPE_DIR
      dv().setUint32(outPtr + 4, enc.encode(entry.path).length, true);
      return ESUCCESS;
    },
    fd_prestat_dir_name(fd, pathPtr, pathLen) {
      const entry = fds.get(fd);
      if (!entry || !entry.prestat) return EBADF;
      const bytes = enc.encode(entry.path);
      u8().set(bytes.subarray(0, pathLen), pathPtr);
      return ESUCCESS;
    },
    fd_fdstat_get(fd, outPtr) {
      const entry = fds.get(fd);
      if (fd <= 2) {
        dv().setUint8(outPtr, 2); // character device
        dv().setUint16(outPtr + 2, 0, true);
        dv().setBigUint64(outPtr + 8, 0xffff_ffffn, true);
        dv().setBigUint64(outPtr + 16, 0xffff_ffffn, true);
        return ESUCCESS;
      }
      if (!entry) return EBADF;
      dv().setUint8(outPtr, entry.isDir ? FILETYPE_DIRECTORY : FILETYPE_REGULAR_FILE);
      dv().setUint16(outPtr + 2, 0, true);
      dv().setBigUint64(outPtr + 8, 0xffff_ffff_ffffn, true);
      dv().setBigUint64(outPtr + 16, 0xffff_ffff_ffffn, true);
      return ESUCCESS;
    },
    fd_filestat_get(fd, outPtr) {
      const entry = fds.get(fd);
      if (!entry) return EBADF;
      const st = vfs.stat(entry.path);
      if (!st) return ENOENT;
      writeFilestat(dv(), outPtr, st.filetype, st.size, vfs.mtimeNs, hashIno(entry.path));
      return ESUCCESS;
    },
    path_filestat_get(dirFd, _flags, pathPtr, pathLen, outPtr) {
      const dir = fds.get(dirFd);
      if (!dir || !dir.isDir) return EBADF;
      const rel = dec.decode(u8().subarray(pathPtr, pathPtr + pathLen));
      const full = normPath(dir.path, rel);
      const st = vfs.stat(full);
      if (!st) return ENOENT;
      writeFilestat(dv(), outPtr, st.filetype, st.size, vfs.mtimeNs, hashIno(full));
      return ESUCCESS;
    },
    path_open(dirFd, _dirflags, pathPtr, pathLen, oflags, _rBase, _rInh, _fdflags, outFdPtr) {
      const dir = fds.get(dirFd);
      if (!dir || !dir.isDir) return EBADF;
      const rel = dec.decode(u8().subarray(pathPtr, pathPtr + pathLen));
      const full = normPath(dir.path, rel);
      const st = vfs.stat(full);
      if (!st) return ENOENT;
      if ((oflags & OFLAGS_DIRECTORY) && st.filetype !== FILETYPE_DIRECTORY) return ENOTDIR;
      const fd = nextFd++;
      fds.set(fd, { path: full, isDir: st.filetype === FILETYPE_DIRECTORY, offset: 0, prestat: false });
      dv().setUint32(outFdPtr, fd, true);
      return ESUCCESS;
    },
    fd_read(fd, iovsPtr, iovsLen, nreadPtr) {
      const entry = fds.get(fd);
      if (!entry || entry.isDir) return EBADF;
      const data = vfs.files.get(entry.path);
      if (!data) return ENOENT;
      let total = 0;
      const view = dv();
      const mem = u8();
      for (let i = 0; i < iovsLen; i++) {
        const ptr = view.getUint32(iovsPtr + i * 8, true);
        const len = view.getUint32(iovsPtr + i * 8 + 4, true);
        const avail = Math.max(0, data.length - entry.offset);
        const n = Math.min(len, avail);
        if (n > 0) {
          mem.set(data.subarray(entry.offset, entry.offset + n), ptr);
          entry.offset += n;
          total += n;
        }
      }
      view.setUint32(nreadPtr, total, true);
      return ESUCCESS;
    },
    fd_readdir(fd, bufPtr, bufLen, cookie, bufUsedPtr) {
      const entry = fds.get(fd);
      if (!entry || !entry.isDir) return EBADF;
      const children = vfs.childrenOf(entry.path);
      const view = dv();
      const mem = u8();
      let pos = 0;
      for (let idx = Number(cookie); idx < children.length; idx++) {
        const child = children[idx];
        const nameBytes = enc.encode(child.name);
        const recLen = 24 + nameBytes.length;
        if (pos + 24 > bufLen) {
          pos = bufLen;
          break;
        }
        view.setBigUint64(bufPtr + pos + 0, BigInt(idx + 1), true); // d_next
        const childPath = normPath(entry.path, child.name);
        view.setBigUint64(bufPtr + pos + 8, BigInt(hashIno(childPath)), true); // d_ino
        view.setUint32(bufPtr + pos + 16, nameBytes.length, true); // d_namlen
        view.setUint8(bufPtr + pos + 20, child.isDir ? FILETYPE_DIRECTORY : FILETYPE_REGULAR_FILE);
        pos += 24;
        const copyLen = Math.min(nameBytes.length, bufLen - pos);
        mem.set(nameBytes.subarray(0, copyLen), bufPtr + pos);
        pos += copyLen;
        if (copyLen < nameBytes.length) break;
      }
      view.setUint32(bufUsedPtr, pos, true);
      return ESUCCESS;
    },
    fd_seek(fd, offset, whence, outPtr) {
      const entry = fds.get(fd);
      if (!entry || entry.isDir) return EBADF;
      const data = vfs.files.get(entry.path);
      const size = data ? data.length : 0;
      const off = Number(offset);
      let next = entry.offset;
      if (whence === 0) next = off;
      else if (whence === 1) next = entry.offset + off;
      else if (whence === 2) next = size + off;
      else return EINVAL;
      if (next < 0) return EINVAL;
      entry.offset = next;
      dv().setBigUint64(outPtr, BigInt(next), true);
      return ESUCCESS;
    },
    fd_write(fd, iovsPtr, iovsLen, nwrittenPtr) {
      // Absorb stdout/stderr writes quietly.
      const view = dv();
      let total = 0;
      for (let i = 0; i < iovsLen; i++) {
        total += view.getUint32(iovsPtr + i * 8 + 4, true);
      }
      view.setUint32(nwrittenPtr, total, true);
      return ESUCCESS;
    },
    fd_close(fd) {
      fds.delete(fd);
      return ESUCCESS;
    },
    path_create_directory() {
      return ENOSYS;
    },
    path_readlink() {
      return EINVAL;
    },
  };

  const mod = source instanceof WebAssembly.Module ? source : await WebAssembly.compile(source);
  const instance = await WebAssembly.instantiate(mod, { wasi_snapshot_preview1: wasi });
  memory = /** @type {WebAssembly.Memory} */ (instance.exports.memory);
  const exports = /** @type {any} */ (instance.exports);

  function readPacked(packed) {
    const ptr = Number((packed >> 32n) & 0xffff_ffffn);
    const len = Number(packed & 0xffff_ffffn);
    const text = dec.decode(new Uint8Array(memory.buffer, ptr, len));
    exports.dealloc(ptr, len);
    return JSON.parse(text);
  }

  return {
    vfs,
    check(fileMap) {
      vfs.setProjectFiles(fileMap);
      const t0 = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const res = readPacked(exports.check_project());
      const t1 = typeof performance !== 'undefined' ? performance.now() : Date.now();
      res.elapsed_ms = Math.max(0.1, Number((t1 - t0).toFixed(1)));
      return res;
    },
    packs() {
      return readPacked(exports.list_packs());
    },
  };
}
