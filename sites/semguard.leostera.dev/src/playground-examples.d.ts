declare module '*playground-examples.js' {
  export const BUNDLE_FOR_LANG: Record<string, string>;
  export interface PlaygroundExample {
    id: string;
    title: string;
    blurb: string;
    entry: string;
    files: Record<string, string>;
  }
  export interface PlaygroundLanguage {
    id: string;
    name: string;
    group: string;
    examples: PlaygroundExample[];
  }
  export const PLAYGROUND_LANGUAGES: PlaygroundLanguage[];
}

declare module '*wasi-vfs.js' {
  export function loadSemguardWasm(source: ArrayBuffer | Uint8Array | WebAssembly.Module): Promise<unknown>;
}
