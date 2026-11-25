// What capture.mjs gives anti-slop's tests for oxlint's RuleTester: each case, written out.
export const defineRule = (rule) => rule;

export class RuleTester {
  constructor(options) {
    this.lang = options?.languageOptions?.parserOptions?.lang ?? null;
  }

  run(name, _rule, { valid, invalid }) {
    const write = (test, errors) => {
      const it = typeof test === "string" ? { code: test } : test;
      const row = {
        rule: name.replace(/^(anti-slop|effect)\//, ""),
        code: it.code,
        errors: errors ?? (Array.isArray(it.errors) ? it.errors.length : it.errors),
        filename: it.filename ?? null,
        options: it.options ?? null,
        lang: it.languageOptions?.parserOptions?.lang ?? this.lang,
      };
      process.stdout.write(`${JSON.stringify(row)}\n`);
    };
    for (const test of valid) write(test, 0);
    for (const test of invalid) write(test);
  }
}
