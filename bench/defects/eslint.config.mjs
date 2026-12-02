// ESLint, configured to catch the TypeScript defects bench/defects.ts makes, and nothing
// else: each rule is the one ESLint's ecosystem has for one defect.
import tseslint from "typescript-eslint";
import { importX } from "eslint-plugin-import-x";
import { createTypeScriptImportResolver } from "eslint-import-resolver-typescript";

export default [
  { ignores: ["**/node_modules/**", "**/dist/**", "**/build/**", "**/.*/**"] },
  {
    files: ["**/*.ts", "**/*.tsx", "**/*.mts", "**/*.cts"],
    languageOptions: { parser: tseslint.parser },
    plugins: { "@typescript-eslint": tseslint.plugin, "import-x": importX },
    settings: {
      ...importX.flatConfigs.typescript.settings,
      "import-x/resolver-next": [createTypeScriptImportResolver()],
    },
    linterOptions: { reportUnusedDisableDirectives: "off" },
    rules: {
      "no-console": "error",
      "no-empty": "error",
      "@typescript-eslint/no-non-null-assertion": "error",
      "import-x/no-cycle": "error",
      // The project's layer: the core doesn't depend on the handlers.
      "import-x/no-restricted-paths": [
        "error",
        { zones: [{ target: "**/semguard-core.ts", from: "**/semguard-http.ts", message: "The core doesn't depend on the handlers." }] },
      ],
    },
  },
];
