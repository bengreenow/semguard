// Reads every RuleTester case of an anti-slop checkout into cases.jsonl: its rule, code,
// file name, options and how many errors anti-slop expects.
//
//   node capture.mjs <anti-slop checkout> > cases.jsonl
import { readdirSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const tester = pathToFileURL(join(import.meta.dirname, "tester.mjs")).href;
registerHooks({
  resolve(specifier, context, next) {
    if (specifier === "oxlint/plugins-dev" || specifier === "@oxlint/plugins") {
      return { url: tester, shortCircuit: true };
    }
    return next(specifier, context);
  },
});

const root = process.argv[2];
for (const dir of ["src/rules", "src/effect/rules"]) {
  for (const name of readdirSync(join(root, dir)).sort()) {
    if (!name.endsWith(".test.ts") || name.endsWith("-cli.test.ts")) continue;
    await import(pathToFileURL(join(root, dir, name)).href);
  }
}
