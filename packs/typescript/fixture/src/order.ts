import { button } from "@acme/ui/src/button";
import { card } from "@acme/ui";

export interface Order {
  lines: number[];
  note?: string;
}

export function total(order: any): number {
  return (order as Order).lines.reduce((sum, line) => sum + line, 0);
}

export function noted(order: Order): string {
  return order.note!.trim();
}

export const kinds = ["a", "b"] as const;

export function parse(text: string): Order | undefined {
  try {
    return JSON.parse(text) as Order;
  } catch {}
  try {
    return undefined;
  } catch (error) {
    console.error(error);
    throw error;
  }
}

export function debug(order: Order): void {
  console.log(order);
  debugger;
}

export function sorted(order: Order): number[] {
  return [...order.lines].sort().concat([...order.lines].sort((a, b) => a - b));
}

export function isOrder(value: unknown): value is Order {
  return typeof value === "object" && value !== null && "lines" in value;
}

export function checkOrder(value: unknown): value is Order {
  return isOrder(value);
}

export function state(): unknown {
  return (window as unknown as { __shop: unknown }).__shop;
}

export const shop = window.__shop;

export const endpoint = "https://api.shop.example/orders";
export const local = "http://localhost:8787";

export function handlers(orders: Order[]) {
  return orders.map((order) => () => () => order.lines.length);
}

// @ts-ignore
export const ignored: number = "1";
// @ts-expect-error
export const expected: number = "2";
// @ts-expect-error: a string where a number goes, on purpose.
export const explained: number = "3";
// eslint-disable-next-line no-console
export const quiet = 1;
// eslint-disable-next-line no-console -- the CLI prints its output.
export const said = 2;

export { button, card };

export function parseOrIgnore(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    /* malformed payload falls back to undefined */
  }
  try {
    return JSON.parse(text);
  } catch { /* single-line explanation */ }
  return undefined;
}

function fit(n: number): number {
  return n;
}

export const fitted = fit(1);

// init follows from key.
// eslint-disable-next-line no-console
export const explainedAbove = 3;
