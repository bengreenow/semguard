import { PLAYGROUND_LANGUAGES as builtIns, type PlaygroundExample } from '../public/playground-examples.js';

import { rubricExamples } from './rubric-examples.ts';

export interface FieldRule extends PlaygroundExample {
  lang: string;
  repo: string;
  rule: string;
  mark: string;
  snippet?: string;
}

export const fieldRules: FieldRule[] = [
  {
    "repo": "git-twig",
    "lang": "rust",
    "rule": "no-replacing-rename",
    "id": "no-replacing-rename",
    "title": "Never rename over someone else’s work.",
    "blurb": "Checking the destination first leaves a race. Install the staged file with the project’s exclusive rename instead.",
    "entry": "src/lib.rs",
    "mark": "std::fs::rename(stage, dest)",
    "files": {
      "Cargo.toml": "[package]\nname = \"git-twig\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
      "src/lib.rs": "use std::{io, path::Path};\n\npub fn install(stage: &Path, dest: &Path)\n    -> io::Result<()> {\n    std::fs::rename(stage, dest)\n}\n",
      "semguard.toml": "[rules]\npacks = [\"rust\"]\n",
      ".semguard/rules/no-replacing-rename.dl": "% A rename refuses an occupied destination: use `crate::rename::exclusive`.\n%\n% std::fs::rename replaces whatever is there, so checking first races with the\n% very writer the check looks for. A rename that may replace says why:\n% `// semguard: -no-replacing-rename -- <why nothing else writes there>`.\n% RFD0013, specs/staging_lifecycle.spock, specs/index_install.spock.\nref(From, \"std::fs::rename\", _, File, Line), within(From, \"git_twig\"), !rust:test_only(From)\n"
    }
  },
  {
    "repo": "fatedb",
    "lang": "typescript",
    "rule": "examples-use-public-api",
    "id": "examples-use-public-api",
    "title": "Examples use the API customers get.",
    "blurb": "A relative import reaches inside the package. Import FactInput from the published fatedb entry point instead.",
    "entry": "examples/demo.ts",
    "mark": "\"../packages/fatedb/src/client\"",
    "files": {
      "package.json": "{}",
      "packages/fatedb/src/client.ts": "export type FactInput = { entity: string };\n",
      "examples/demo.ts": "import type { FactInput } from\n  \"../packages/fatedb/src/client\";\n\nexport function entity(fact: FactInput) {\n  return fact.entity;\n}\n",
      "semguard.toml": "[rules]\npacks = [\"typescript\"]\n",
      ".semguard/rules/examples-use-public-api.dl": "% Example apps (`examples/`) consume `fatedb` only through its published package entrypoints, never internal `packages/fatedb/src/` paths.\n%\n% Keeps examples honest as real downstream consumers of the built package.\n\nts:import(File, _, Target, _, Line),\nstartsWith(File, \"examples/\"),\nstartsWith(Target, \"packages/fatedb/src/\")\n"
    }
  },
  {
    "repo": "fatedb",
    "lang": "spock",
    "rule": "spock-has-bug-model",
    "id": "spock-has-bug-model",
    "title": "Show the bug this spec catches.",
    "blurb": "A passing model alone doesn’t exercise the failure. Add a model that introduces the bug and expects the invariant to fail.",
    "entry": "specs/publish.spock",
    "mark": "model fixed",
    "files": {
      "specs/publish.spock": "const DROP: Bool;\nstruct State { stored: Bool }\nimpl State {\n    action init() -> State { State { stored: true } }\n    action next(self) -> State { State { stored: !DROP } }\n    fn kept(self) -> Bool { self.stored }\n}\n\nmodel fixed {\n    const DROP = false;\n    init = State::init;\n    next = State::next;\n    invariants = [State::kept];\n}\n",
      "semguard.toml": "[rules]\npacks = [\"spock\"]\n",
      ".semguard/rules/spock-has-bug-model.dl": "% Every Spock spec in `specs/` must include at least one failing bug model (`expect = ...`).\n%\n% A spec whose invariants or properties are never tripped by a counterexample model cannot prove they detect regressions.\n\nhas_bug_model(File) :-\n  spock:file(File),\n  spock:node(SetNode, \"model_set\", _, _, _),\n  spock:parent(KeyNode, SetNode, _, _),\n  spock:text(KeyNode, \"expect\").\n\nspock:file(File),\nstartsWith(File, \"specs/\"),\n!has_bug_model(File)\n"
    },
    "snippet": "model fixed {\n    const DROP = false;\n    init = State::init;\n    next = State::next;\n    invariants = [State::kept];\n}"
  },
  {
    "repo": "axo",
    "lang": "swift",
    "rule": "swift/no-force-cast",
    "id": "no-force-cast",
    "title": "A view lookup shouldn’t crash the app.",
    "blurb": "If the view has the wrong type, as! traps. Use a conditional cast and handle the missing label.",
    "entry": "Sources/UI/Label.swift",
    "mark": "as! UILabel",
    "files": {
      "Package.swift": "// swift-tools-version: 5.9\n",
      "Sources/UI/Label.swift": "import UIKit\n\nfunc title(in view: UIView) -> String? {\n    let label = view as! UILabel\n    return label.text\n}\n",
      "semguard.toml": "[rules]\npacks = [\"swift\"]\n"
    }
  },
  {
    "repo": "cargo-gc",
    "lang": "yaml",
    "rule": "yaml/gha-permissions-write-all",
    "id": "gha-permissions-write-all",
    "title": "A read-only CI job needs a read-only token.",
    "blurb": "This job only checks the toolchain. Remove write-all and grant only the permissions its steps need.",
    "entry": ".github/workflows/check.yml",
    "mark": "permissions: write-all",
    "files": {
      ".github/workflows/check.yml": "name: check\non: push\npermissions: write-all\njobs:\n  version:\n    runs-on: ubuntu-latest\n    steps:\n      - run: rustc --version\n",
      "semguard.toml": "[rules]\npacks = [\"yaml\"]\n"
    }
  },
  {
    "repo": "git-twig",
    "lang": "bash",
    "rule": "bash/local-masks-exit-status",
    "id": "local-masks-exit-status",
    "title": "Don’t let a declaration hide a failed command.",
    "blurb": "local returns its own status, not git’s. Declare the variable first, then assign and handle a failed lookup.",
    "entry": "scripts/revision.sh",
    "mark": "local head=$(git rev-parse HEAD)",
    "files": {
      "scripts/revision.sh": "revision() {\n  local head=$(git rev-parse HEAD)\n  printf '%s\\n' \"$head\"\n}\n",
      "semguard.toml": "[rules]\npacks = [\"bash\"]\n"
    }
  },
  {
    "repo": "axo",
    "lang": "csharp",
    "rule": "csharp/no-sync-over-async",
    "id": "no-sync-over-async",
    "title": "Don’t block a thread waiting for a Task.",
    "blurb": "Return a Task and await the response instead of synchronously waiting for Result.",
    "entry": "src/Feed.cs",
    "mark": "client.GetStringAsync(\"/feed\").Result",
    "files": {
      "Feed.csproj": "<Project Sdk=\"Microsoft.NET.Sdk\"></Project>\n",
      "src/Feed.cs": "using System.Net.Http;\n\nclass Feed(HttpClient client) {\n    public string Load() {\n        return client.GetStringAsync(\"/feed\").Result;\n    }\n}\n",
      "semguard.toml": "[rules]\npacks = [\"csharp\"]\n"
    }
  },
  {
    "repo": "axo",
    "lang": "python",
    "rule": "python/tls-verify-disabled",
    "id": "tls-verify-disabled",
    "title": "Verify the server before reading its response.",
    "blurb": "Remove the verification override. For an internal service, configure its trusted CA rather than accepting any certificate.",
    "entry": "client.py",
    "mark": "verify=False",
    "files": {
      "pyproject.toml": "[project]\nname = \"client\"\n",
      "client.py": "import httpx\n\ndef fetch_status(url):\n    return httpx.get(url, verify=False)\n",
      "semguard.toml": "[rules]\npacks = [\"python\"]\n"
    }
  },
  {
    "repo": "cargo-gc",
    "lang": "ruby",
    "rule": "ruby/rescue-exception",
    "id": "rescue-exception",
    "title": "Retry the request, not the shutdown signal.",
    "blurb": "Rescuing Exception catches interrupts and process exits too. Rescue only the failure this retry can handle.",
    "entry": "lib/download.rb",
    "mark": "rescue Exception",
    "files": {
      "Gemfile": "source \"https://rubygems.org\"\n",
      "lib/download.rb": "def download(client, url)\n  client.fetch(url)\nrescue Exception\n  client.retry_later(url)\nend\n",
      "semguard.toml": "[rules]\npacks = [\"ruby\"]\n"
    }
  }
];
export const playgroundLanguages = builtIns.map(lang => ({
  ...lang,
  examples: [...lang.examples, ...fieldRules.filter(rule => rule.lang === lang.id), ...rubricExamples.filter(e => e.lang === lang.id)],
}));
