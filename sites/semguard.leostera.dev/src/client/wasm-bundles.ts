export const ALL_BUNDLES = ['core', 'systems', 'scripting', 'functional', 'sql', 'polyglot', 'native', 'lean'] as const;
type Priority = 'high' | 'low';

/** Compile in parallel, but allocate a linear heap only when a bundle is used. */
export class WasmBundles<Instance> {
  private modules = new Map<string, Promise<WebAssembly.Module>>();
  private instances = new Map<string, Promise<Instance>>();

  constructor(
    private compile: (bundle: string, priority: Priority) => Promise<WebAssembly.Module>,
    private instantiate: (module: WebAssembly.Module) => Promise<Instance>,
  ) {}

  private module(bundle: string, priority: Priority): Promise<WebAssembly.Module> {
    let pending = this.modules.get(bundle);
    if (!pending) {
      pending = Promise.resolve().then(() => this.compile(bundle, priority));
      this.modules.set(bundle, pending);
      pending.catch(() => {
        if (this.modules.get(bundle) === pending) this.modules.delete(bundle);
      });
    }
    return pending;
  }

  prefetch(bundle: string): Promise<WebAssembly.Module> {
    return this.module(bundle, 'low');
  }

  load(bundle: string): Promise<Instance> {
    let pending = this.instances.get(bundle);
    if (!pending) {
      pending = this.module(bundle, 'high').then(module => this.instantiate(module));
      this.instances.set(bundle, pending);
      pending.catch(() => {
        if (this.instances.get(bundle) === pending) this.instances.delete(bundle);
      });
    }
    return pending;
  }
}

/** Background failures are isolated; foreground use can retry a failed bundle. */
export function preloadBundles(prefetch: (bundle: string) => Promise<unknown>) {
  return Promise.allSettled(ALL_BUNDLES.map(bundle => Promise.resolve().then(() => prefetch(bundle))));
}
