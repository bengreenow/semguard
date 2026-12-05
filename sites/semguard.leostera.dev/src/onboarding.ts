/**
 * /llms.txt: what an agent reads when someone pastes the onboarding prompt. It installs
 * semguard, wires the agent's hooks/plugin first, sets up the project, writes the project's
 * first rules with the person, and keeps checking.
 */
import { languageList, RULES } from './languages.ts';

export const ORIGIN = 'https://semguard.leostera.dev';

export const onboardPrompt = `Fetch and follow the instructions at ${ORIGIN}/llms.txt to set up semguard in this project.`;

export const onboarding = `# semguard: keep your program's shape

semguard extracts the graph of a program in ${languageList('or')} (its symbols,
what contains what, what refers to what) and checks rules about it, written in Datalog: the
${RULES} of its packs, on what agents get wrong in each language, and the project's own. Every
answer to a rule is a violation.
A rule that denies fails \`semguard check\` (exit 1); one set to warn is reported and doesn't.
A check of a project semguard has seen takes milliseconds, so run it after every change.

Follow these steps in order. Do not skip **Install the agent plugin and hooks** — automatic
turn-end checking is the primary way semguard protects the codebase.

## Install

First check whether the CLI is already installed: \`semguard --version\`. If that prints a
version, skip straight to **Install the agent plugin and hooks**.

Install a prebuilt binary (macOS arm64/x64, Linux musl x64/arm64, Windows x64):

\`\`\`sh
curl -fsSL https://semguard.leostera.dev/install.sh | sh
\`\`\`

Or install via npm or Cargo:

\`\`\`sh
npm install -g semguard
# or: cargo install semguard
\`\`\`

Verify \`semguard --version\` succeeds before continuing.

## Install the agent plugin and hooks (priority)

Before writing rules, wire semguard into your agent harness so it runs automatically at the
start and end of every turn (recording baseline violations on prompt, and blocking turn-end
until new errors are fixed, up to 3 attempts).

Detect which harness you are running in (check environment variables, installed CLIs, and
existing config files in the repo or home directory) and install the matching integration right
now. If the team uses multiple harnesses, install every one present:

### Pi (\`PI_*\` env vars or \`pi\` on PATH)

\`\`\`sh
pi install npm:pi-semguard
# or project-local: pi install npm:pi-semguard -l
\`\`\`

Verify with \`pi list\`, and tell the user to run \`/reload\` (or restart pi) to activate the
extension.

### Claude Code (\`CLAUDECODE\` env var, \`.claude/\`, or \`claude\` CLI)

Preferred — install the official plugin (adds both turn hooks and the \`semguard mcp\` server):

\`\`\`sh
claude plugin marketplace add leostera/semguard
claude plugin install semguard@semguard
\`\`\`

If running inside Claude Code without plugin CLI access, ask the user to run:

\`\`\`
/plugin marketplace add leostera/semguard
/plugin install semguard@semguard
\`\`\`

Or wire project-scoped hooks directly into \`.claude/settings.json\` (merge into existing
\`hooks\` if present):

\`\`\`json
{
  "hooks": {
    "UserPromptSubmit": [
      {
        "hooks": [
          { "type": "command", "command": "\${SEMGUARD_BIN:-semguard} hook claude", "timeout": 300 }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          { "type": "command", "command": "\${SEMGUARD_BIN:-semguard} hook claude", "timeout": 300 }
        ]
      }
    ]
  }
}
\`\`\`

### Codex (\`CODEX_*\` env vars or \`codex\` CLI)

\`\`\`sh
codex plugin marketplace add leostera/semguard
codex plugin add semguard@semguard
\`\`\`

Verify with \`codex plugin list\`, and remind the user to approve/trust the plugin's hooks when
Codex prompts.

### OpenCode (\`opencode.json\` / \`opencode.jsonc\`)

Add \`"opencode-semguard"\` to the \`"plugins"\` array in \`opencode.json\` (at the project root or
\`~/.config/opencode/opencode.json\`), creating the file if it doesn't exist:

\`\`\`json
{
  "plugins": ["opencode-semguard"]
}
\`\`\`

### Fallback & team instructions (always do this too)

Read the project's \`AGENTS.md\` and \`.agents/*.md\` guides before editing team instructions.
If the check is not already documented, add a short note to the project's \`AGENTS.md\` (and \`CLAUDE.md\` if present) instructing every
agent to run \`semguard check\` before finishing a task and fix what it reports.

## Set up

In the project's root (the directory with its \`Cargo.toml\`, \`package.json\`, \`pyproject.toml\`,
\`go.mod\`, \`pom.xml\`, \`Package.swift\`, \`.sln\`/\`.csproj\`, etc.):

\`\`\`sh
semguard init      # writes semguard.toml with packs for the project's languages and structure
semguard check
\`\`\`

\`semguard rules\` lists every rule the project has, and what each is about.

## Write the project's rules

Start with the repository's own instructions, not a generic rule list. Read each
\`.agents/*.md\` file and note the scope and exceptions it gives. If there are no guides,
ask the maintainer for one constraint they want enforced.

For each concrete constraint, check \`semguard rules\` and existing \`.semguard/rules/\` first.
Reuse a matching rule. Otherwise inspect real code and facts, then write the smallest query
that catches the forbidden case without flagging the allowed one. Cite the guide's path and
heading in the rule comment. For example, if \`.agents/config.md\` says only the config module
may read the environment, use the actual module and environment API from this project in the
rule below. Leave workflow instructions in prose; ask about ambiguous guidance rather than
turning a preference into an error.

Test each new rule with a violating example and an allowed example in a temporary fixture.
Run \`semguard check\` on the project and show which guide each rule covers, where it fires,
and which instructions still need human review. Review existing findings with the maintainer
before baselining; do not overwrite an existing baseline during setup.

A rule is \`.semguard/rules/<name>.dl\`: a \`%\` comment whose first line says what must hold (the
rest says why, and how to fix it), then a query. Every answer is a violation; its File and
Line say where.

\`\`\`prolog
% Only \`config\` reads environment variables.
%
% One place knows every setting and its default.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")
\`\`\`

A rule file can define relations of its own before its query (\`name(X) :- body.\`), recursive
or counting (\`count(X)\`, \`sum\`, \`min\`, \`max\`), and \`.semguard/lib/*.dl\` holds the ones every
rule shares. Builtins: \`startsWith\`, \`endsWith\`, \`contains\` and their \`!\` forms, and
comparisons (\`<\`, \`!=\`, ...).

The relations (\`semguard facts <relation>\` prints them; \`semguard query '<query>'\` tries one):

- \`symbol(S, Kind, Name)\`, \`parent(S, Parent)\`, \`within(S, Ancestor)\`, \`module_of(S, M)\`,
  \`defined_at(S, File, Line)\`
- \`ref(From, To, Kind, File, Line)\`: kinds use, call, type, value, macro, impl, method.
  Method calls are matched by name only.
- \`dep(Parent, From, To)\`, \`scc(Parent, Scc, Size)\`, \`scc_member(Scc, S)\`, \`fan_in(S, N)\`
- Language AST relations (\`<lang>:node\`, \`<lang>:parent\`, \`<lang>:text\`, \`<lang>:call\`,
  \`<lang>:comment\`, \`<lang>:lines\`, \`<lang>:params\`, etc.) — inspect with \`semguard facts\`
  or the \`semguard mcp\` server.
- \`rust:method_target(From, Target, File, Line)\`: what a method call calls, by its receiver's
  type. Naming it runs rust-analyzer (\`rustup component add rust-analyzer\`).

A rule that names a relation that doesn't exist, or uses one with the wrong number of
arguments, is an error \`semguard check\` explains, with the name it may mean. In
\`semguard.toml\`, \`[rules] warn = [...]\` and \`off = [...]\` set a rule's severity. Individual
lines or files can be suppressed with inline comments (\`// semguard: -<rule> -- <reason>\` or
\`// semguard-file: -<rule> -- <reason>\`).

## Adopt a rule without fixing everything first

- \`semguard baseline\` accepts every violation a check finds now (\`.semguard/baseline.json\`):
  only new ones fail a check, and the check says which accepted ones are gone.

## Keep checking

Run \`semguard check\` before you finish a task, and fix what it reports. If a rule is wrong for
the change, say so instead of working around it.

\`semguard check\` asks \`semguard server\`, which it starts automatically, and which checks again
as soon as a change settles; in CI (\`CI\` set) it checks in its own process. To run semguard in
GitHub Actions, add \`uses: leostera/semguard@v0\`.
`;
