/**
 * /llms.txt: what an agent reads when someone pastes the onboarding prompt. It installs anvil,
 * sets it up in the project, writes the project's first rules with the person, and keeps
 * checking.
 */
export const ORIGIN = 'https://anvil.leostera.dev';

export const onboardPrompt = `Fetch and follow the instructions at ${ORIGIN}/llms.txt to set up anvil in this project.`;

export const onboarding = `# anvil: keep your program's shape

anvil extracts the graph of a program in Rust, TypeScript, Swift, C# or Python (its symbols,
what contains what, what refers to what) and checks rules about it, written in Datalog: the
211 of its packs, on what agents get wrong in each language, and the project's own. Every
answer to a rule is a violation.
A rule that denies fails \`anvil check\` (exit 1); one set to warn is reported and doesn't.
A check of a project anvil has seen takes milliseconds, so run it after every change.

## Install

First check whether it is there: \`anvil --version\`. If that prints a version, skip to Set up.

It needs git and a recent stable Rust (it's built with 1.100). The source is private for now:
if \`git ls-remote https://github.com/leostera/anvil\` fails, ask the person for access. Then,
with cargo fetching through git so it uses the person's credentials:

\`\`\`sh
CARGO_NET_GIT_FETCH_WITH_CLI=true cargo install --git https://github.com/leostera/anvil anvil
\`\`\`

## Set up

In the project's root (the directory with its Cargo.toml, package.json or tsconfig.json,
Package.swift, .sln or .csproj, pyproject.toml or setup.py):

\`\`\`sh
anvil init    # anvil.toml, with the packs for the project's languages and structure
anvil baseline  # accept what they find today, so only new violations fail a check
anvil check
\`\`\`

\`anvil rules\` lists every rule the project has, and what each is about.

## Write the project's rules

Ask the person what must stay true about their program: which module alone reads the
environment or the clock, which layers may not call which, what is being replaced. Write each
as a rule, check it finds what it should (plant a violation, run \`anvil check\`, remove it),
and show the person what it finds today.

A rule is \`.anvil/rules/<name>.dl\`: a \`%\` comment whose first line says what must hold (the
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
or counting (\`count(X)\`, \`sum\`, \`min\`, \`max\`), and \`.anvil/lib/*.dl\` holds the ones every
rule shares. Builtins: \`startsWith\`, \`endsWith\`, \`contains\` and their \`!\` forms, and
comparisons (\`<\`, \`!=\`, ...).

The relations (\`anvil facts <relation>\` prints them; \`anvil query '<query>'\` tries one):

- \`symbol(S, Kind, Name)\`, \`parent(S, Parent)\`, \`within(S, Ancestor)\`, \`module_of(S, M)\`,
  \`defined_at(S, File, Line)\`
- \`ref(From, To, Kind, File, Line)\`: kinds use, call, type, value, macro, impl, method.
  Method calls are matched by name only.
- \`dep(Parent, From, To)\`, \`scc(Parent, Scc, Size)\`, \`scc_member(Scc, S)\`, \`fan_in(S, N)\`
- \`rust:crate\`, \`rust:visibility\`, \`rust:trait_impl\`, \`rust:inherent_impl\`, \`rust:impl_count\`,
  \`rust:attribute\`, \`rust:derive\`, \`rust:test_only\`, \`rust:unsafe\`, \`rust:method_call\`,
  \`rust:unresolved\`
- Bodies and signatures: \`rust:lines\`, \`rust:params\`, \`rust:param\`, \`rust:returns\`,
  \`rust:nesting\`, \`rust:body_hash\`, \`rust:body_shape\`, \`rust:forwards\`, \`rust:delegates\`,
  \`rust:field\`, \`rust:literal\`
- Cargo: \`cargo:package(P, Dir)\`, \`cargo:dependency(P, Name, Kind, Source)\`
- \`rust:method_target(From, Target, File, Line)\`: what a method call calls, by its receiver's
  type. Naming it runs rust-analyzer (\`rustup component add rust-analyzer\`): seconds to a
  minute on each change, then kept.

A rule that names a relation that doesn't exist, or uses one with the wrong number of
arguments, is an error \`anvil check\` explains, with the name it may mean. In \`anvil.toml\`, \`[rules] warn = [...]\`
and \`off = [...]\` set a rule's severity.

## Adopt a rule without fixing everything first

- \`anvil baseline\` accepts every violation a check finds now (\`.anvil/baseline.json\`):
  only new ones fail a check, and the check says which accepted ones are gone.
- \`anvil check --base main\` fails only on violations main didn't have. A rule can read
  main's facts as \`base:<relation>\`: \`!base:ref(From, To, _, _, _)\` is "no new callers".
  Such a rule runs only with \`--base\`.

## Keep checking

Run \`anvil check\` before you finish a task, and fix what it reports. If a rule is wrong for
the change, say so instead of working around it. Add that to the project's AGENTS.md so
every agent does it.

In Pi, pi-anvil does it for you: when a run is about to settle, it hands the agent the
violations the run introduced. From a checkout of anvil: \`pi install ./packages/pi-anvil\`.

\`anvil check\` asks \`anvil server\`, which it starts, and which checks again as soon as a change
settles; in CI (\`CI\` set) it checks in its own process.
`;
