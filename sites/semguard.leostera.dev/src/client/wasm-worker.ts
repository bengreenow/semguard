/**
 * Dedicated Web Worker for semguard's WASI WASM runtime.
 * Keeps gzip decompression, WebAssembly compilation/instantiation, and
 * synchronous semguard checks completely off the main UI thread so /try
 * stays responsive even on large repositories.
 */
import { loadSemguardWasm } from '../../public/wasi-vfs.js';

interface SemguardInstance {
  check(files: Record<string, string>): unknown;
  packs(): unknown;
}

type WorkerRequest =
  | { id: number; type: 'load'; bundle: string }
  | { id: number; type: 'check'; bundle: string; files: Record<string, string> }
  | { id: number; type: 'packs'; bundle: string };

type WorkerResponse =
  | { id: number; ok: true; data: unknown }
  | { id: number; ok: false; error: string };

interface WorkerGlobal {
  onmessage: ((ev: MessageEvent<WorkerRequest>) => void) | null;
  postMessage(msg: WorkerResponse): void;
}

const workerScope = globalThis as unknown as WorkerGlobal;
const bundles = new Map<string, Promise<SemguardInstance>>();

async function getBundle(bundle: string): Promise<SemguardInstance> {
  let pending = bundles.get(bundle);
  if (!pending) {
    pending = (async () => {
      const resp = await fetch(`/wasm/${bundle}.wasm.gz`);
      if (!resp.ok) throw new Error(`HTTP ${resp.status} loading /wasm/${bundle}.wasm.gz`);
      const ds = new DecompressionStream('gzip');
      const raw = await new Response(resp.body!.pipeThrough(ds)).arrayBuffer();
      return (await loadSemguardWasm(raw)) as SemguardInstance;
    })();
    pending.catch(() => {
      if (bundles.get(bundle) === pending) bundles.delete(bundle);
    });
    bundles.set(bundle, pending);
  }
  return pending;
}

workerScope.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
  const msg = ev.data;
  try {
    const sg = await getBundle(msg.bundle);
    if (msg.type === 'load') {
      workerScope.postMessage({ id: msg.id, ok: true, data: true });
    } else if (msg.type === 'packs') {
      workerScope.postMessage({ id: msg.id, ok: true, data: sg.packs() });
    } else if (msg.type === 'check') {
      const result = sg.check(msg.files);
      workerScope.postMessage({ id: msg.id, ok: true, data: result });
    }
  } catch (err) {
    workerScope.postMessage({
      id: msg.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
