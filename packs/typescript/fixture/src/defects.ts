export async function badAsyncForEach(ids: string[]): Promise<void> {
  ids.forEach(async (id) => {
    await fetchWithSignal(id);
  });
}

export function badPromiseExecutor(): Promise<number> {
  return new Promise(async (resolve) => {
    const val = await Promise.resolve(42);
    resolve(val);
  });
}

export function badThrowLiteral(flag: boolean): void {
  if (flag) {
    throw "something failed";
  }
  throw new Error("good error");
}

export async function badAwaitInLoop(ids: string[]): Promise<void> {
  for (const id of ids) {
    await fetchWithSignal(id);
  }
}

export async function fetchWithoutTimeout(url: string): Promise<Response> {
  return fetch(url);
}

export async function fetchWithSignal(url: string): Promise<Response> {
  return fetch(url, { signal: AbortSignal.timeout(5000) });
}

export function badEval(code: string): unknown {
  const a = eval(code);
  const b = new Function("return 1");
  setTimeout("doThing()", 10);
  return [a, b];
}

export function badInnerHtml(el: HTMLElement, html: string): void {
  el.innerHTML = html;
  el.insertAdjacentHTML("beforeend", html);
}

export function badJsonClone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}

export function generateSessionToken(): string {
  return Math.random().toString(36);
}

export function sampleRoll(): number {
  return Math.random();
}

export function badExit(): void {
  process.exit(1);
}

export function badFloatingThen(p: Promise<number>): void {
  p.then((n) => n + 1);
}

export function goodChainedThen(p: Promise<number>): void {
  p.then((n) => n + 1).catch(() => 0);
}

export function badCatchLogOnly(): void {
  try {
    badExit();
  } catch (err) {
    console.error(err);
  }
}
