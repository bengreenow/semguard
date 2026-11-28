// @ts-nocheck
//  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY.

// ==========
// TODO: fix later
// Previously, we returned the first line.
// const first = lines[0];
// See PR #123 for why.
// A legacy shim for the old clients.
// 🚀 Fast path.

// Helpers

// The total of an order, in cents: tax is added at checkout, and the
// start of the next order resets it.

// A robust, seamless way through.
// The total, as written — not rounded.
export function first(lines: number[]): number {
  return lines[0];
}

export function count(lines: number[]): number {
  // Count the lines.
  const count = lines.length;
  return count;
}
