import { expect, test } from 'bun:test';
import { ALL_BUNDLES, preloadBundles, WasmBundles } from '../src/client/wasm-bundles.ts';
import { BUNDLE_FOR_LANG } from '../public/playground-examples.js';

const module = await WebAssembly.compile(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]));

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

test('preloading covers every supported bundle without waiting for an earlier one', async () => {
  expect(new Set<string>(ALL_BUNDLES)).toEqual(new Set(Object.values(BUNDLE_FOR_LANG)));
  const jobs = new Map(ALL_BUNDLES.map(name => [name, deferred<WebAssembly.Module>()]));
  const started: string[] = [];
  const done = preloadBundles(name => {
    started.push(name);
    return jobs.get(name as typeof ALL_BUNDLES[number])!.promise;
  });
  await Promise.resolve();
  expect(started).toEqual([...ALL_BUNDLES]);
  for (const job of jobs.values()) job.resolve(module);
  expect((await done).every(result => result.status === 'fulfilled')).toBe(true);
});

test('preloading compiles but does not allocate an instance or a WASM heap', async () => {
  const priorities: string[] = [];
  let allocations = 0;
  const cache = new WasmBundles(async (_bundle, priority) => {
    priorities.push(priority);
    return module;
  }, async () => { allocations++; return { check: true }; });
  await preloadBundles(name => cache.prefetch(name));
  expect(priorities).toEqual(ALL_BUNDLES.map(() => 'low'));
  expect(allocations).toBe(0);
  await Promise.all([cache.load('systems'), cache.load('systems')]);
  expect(priorities).toHaveLength(ALL_BUNDLES.length);
  expect(allocations).toBe(1);
});

test('foreground and background users share one in-flight download and compilation', async () => {
  const compile = deferred<WebAssembly.Module>();
  const priorities: string[] = [];
  let allocations = 0;
  const cache = new WasmBundles((_bundle, priority) => {
    priorities.push(priority); return compile.promise;
  }, async () => { allocations++; return { ready: true }; });
  const background = cache.prefetch('core');
  const foreground = cache.load('core');
  expect(cache.load('core')).toBe(foreground);
  await Promise.resolve();
  expect(priorities).toEqual(['low']);
  compile.resolve(module);
  await background;
  expect(await foreground).toEqual({ ready: true });
  expect(allocations).toBe(1);
});

test('starting the selected bundle first gives it foreground fetch priority', async () => {
  const priorities: string[] = [];
  const cache = new WasmBundles(async (_bundle, priority) => {
    priorities.push(priority); return module;
  }, async () => ({ ready: true }));
  const selected = cache.load('core');
  await preloadBundles(name => cache.prefetch(name));
  await selected;
  expect(priorities[0]).toBe('high');
  expect(priorities).toHaveLength(ALL_BUNDLES.length);
});

test('a background failure cannot prevent other bundles loading or a foreground retry', async () => {
  let attempts = 0;
  const cache = new WasmBundles(async bundle => {
    if (bundle === 'core' && attempts++ === 0) throw new Error('temporary network failure');
    return module;
  }, async () => ({ ready: true }));
  const results = await preloadBundles(name => cache.prefetch(name));
  expect(results.filter(result => result.status === 'fulfilled')).toHaveLength(ALL_BUNDLES.length - 1);
  expect(await cache.load('core')).toEqual({ ready: true });
  expect(attempts).toBe(2);
});

test('a failed instantiation can retry without downloading the compiled module again', async () => {
  let downloads = 0;
  let allocations = 0;
  const cache = new WasmBundles(async () => { downloads++; return module; }, async () => {
    if (allocations++ === 0) throw new Error('temporary initialization failure');
    return { ready: true };
  });
  await expect(cache.load('core')).rejects.toThrow('temporary initialization failure');
  expect(await cache.load('core')).toEqual({ ready: true });
  expect(downloads).toBe(1);
});

test('even a synchronous preload failure is isolated', async () => {
  const results = await preloadBundles(name => {
    if (name === 'core') throw new Error('worker unavailable');
    return Promise.resolve();
  });
  expect(results.filter(result => result.status === 'rejected')).toHaveLength(1);
});
