# RFD0016 - Every tree-sitter grammar, one crate each

- Feature Name: `tree_sitter_grammars`
- Status: Accepted (by `leostera`, 2026-11-27, "can we list an add support for all the tree-sitter grammars we can find ? one by one", then "we still want separate anvil-lang-{lang} crates so each language crate can have more specific logic if needed per language ecosystem")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-12-03`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil reads every programming language with a tree-sitter grammar that builds
against its tree-sitter (0.25). Each language is its own crate,
`anvil-lang-<lang>`, as Swift's, C#'s and Python's are (RFD0014). A crate says
what is particular to its language and ecosystem: its grammar, its files, how
its packages are laid out, what its imports name, and what its syntax rules
care about. A shared frontend in `anvil-lang` turns that into the same graph
and per-file facts the other languages have.

A language crate can start as a few queries and grow its own logic where its
ecosystem needs it: Go's packages are directories named by `go.mod`, Java's
are named by `package` lines, Ruby's `require_relative` names a file.

## Motivation

anvil reads five languages. An agent works in many more, and a rule about the
whole program (module cycles, layers, what a function reaches) or about
comments (narrated changes, restated code, vague TODOs) means the same thing
in all of them. Adding a language has meant 600 to 800 lines of hand-written
extraction (Swift, C#) and edits to seven places in `anvil-check`. That
doesn't scale to dozens of languages.

Most of a summary can be read from a grammar's queries. A grammar's
`queries/tags.scm` marks definitions and references, as GitHub's code
navigation reads them: `@definition.function`, `@definition.class`,
`@reference.call`, each with its `@name`. The rest is small and per
language: what its imports look like, which nodes are comments, which nest
control flow.

## The list

The survey is in the research repository
(`personal/anvil/tree-sitter-grammars`). It found:

- 422 crates named `tree-sitter-*`, and 333 grammars once tooling crates,
  crates with fewer than 2,000 downloads and duplicates per repository are
  dropped;
- 215 of the 333 that build with tree-sitter 0.25;
- 99 programming languages anvil doesn't read yet, 89 data, configuration,
  markup or template formats, 6 anvil reads already, and 21 alternatives and
  dialects;
- `tags.scm` shipped by 66 of the 215.

Languages are added one at a time, most used first: Go, Java, C++, C, Ruby,
PHP, Scala, Lua, Bash, PowerShell, Elixir, Haskell, Kotlin, Nix, Solidity,
Zig, R, Dart, OCaml, Objective-C, Julia, Erlang, and on down the list.
Formats without a program's structure (JSON, YAML, Markdown) come after the
programming languages, if at all: a rule has little to say about their graph.

## Design

### A language crate

`anvil-lang-<lang>` implements `anvil_lang::grammar::Grammar`. It provides:

- **Its grammar,** from the grammar's crate (`tree_sitter_go::LANGUAGE`).
- **Its files and where it lives:** extensions, directories that only hold
  what's built or fetched (`vendor`, `_build`), and the manifests that say a
  project is written in it (`go.mod`), for `anvil init` and detection.
- **Its queries,** in `queries/` in the crate:
  - `tags.scm`, its definitions and references, with tags' captures. It
    starts from the grammar's own where there is one, and is anvil's where
    there isn't or where the grammar's misses what rules need.
  - `imports.scm`, what its imports name: `@import.path`, and
    `@import.alias` where an import binds a name.
  - `sites.scm` (optional): the patterns its pack's syntax rules name, each
    capture a kind of its `<prefix>:syntax`: `@site.panic`.
- **Its comments and nesting:** the node kinds that are comments, and those
  that nest control flow, for `<prefix>:nesting`.
- **Its units:** what holds its files (a package, a module, a namespace), as
  its ecosystem lays them out. The crate's `unit` function is plain code, not
  configuration, so a language can read its manifests (`go.mod`'s module
  path, a `package` line) to name them.
- **What its units and files are,** for the shared scopes
  (`anvil_lang::units::Units`): a `package` or a `module`, and whether a
  file sees its whole unit or only what it imports.
- **Its version:** bumped whenever what it extracts changes, as every
  frontend's is.

### The shared frontend

`anvil_lang::grammar` implements `Frontend` for any `Grammar`. It parses a
file once and runs its queries over the tree:

- **Declarations** are the `@definition.*` captures. Each is written in the
  nearest definition around it; a `function` in a type is a `method`. A
  declaration's lines are its node's, and its nesting is how deep the
  language's nesting nodes go in it, not counting declarations inside it.
- **References** are the `@reference.*` captures. A call whose callee is a
  member of a value (`user.save()`) is a call of a method by its name, as
  Rust's, Swift's and Python's are. Any other call is of its name, looked up
  in scope.
- **Imports** are `imports.scm`'s captures, with the path split at the
  language's separators.
- **Comments** are the comment nodes, with the text and lead-in code every
  language has (RFD0006). Doc comments are known by the language's markers.
- **Sites** are `sites.scm`'s captures.

The shared scopes look a name up as most languages with packages do: in the
file's own unit, then in the units its imports name, then by a unit's name
(`fmt.Println`, `App.User`). An import names a unit whose path, or whose
name, its path ends with. These are `anvil_lang::units::UnitScopes`, which
Swift's frontend uses too: they replaced its own copy of the same lookup. A
crate whose language doesn't look names up this way writes its own `Scopes`
(RFD0014) and its own `Frontend`, as Rust and Python do.

Every language gets the core relations (`symbol`, `parent`, `within`, `ref`,
`dep`, cycles) and its own per-file syntax relations from
`syntax_relations!` (`go:comment`, `go:nesting`, `go:call`, `go:syntax`).
The structure pack works on every language as it is.

### A rule ships only where anvil is as good as the incumbent

Every language has a tool its developers already run: golangci-lint for Go,
PMD, Checkstyle and Sonar for Java. A rule in a language's pack ships only
if anvil does that job as well as, or better than, that tool (leostera: "it's
very important we only implement things where we can do a better or as good
a job as the incumbent tool for that language"). anvil is faster on every
turn, but speed doesn't make up for a rule that's wrong more often.

So each rule of a language's own names its incumbent, and is measured against
it on a real project before it ships: the same files, the incumbent set up to
check the same thing (`bench/incumbents/<lang>-<tool>.*`), and every finding
either found by both, or explained. A rule the incumbent does better is
fixed until it isn't, or not shipped. The comment rules and the graph rules
(cycles, layers, what reaches what) have no incumbent in most languages:
they're what anvil adds.

Go, on fzf (91 files), against golangci-lint 2.15 with revive, forbidigo,
nolintlint and funlen:

| rule | anvil | incumbent | what differs |
| --- | --- | --- | --- |
| deep-nesting | 23 functions | revive max-control-nesting: 20 | revive counts an `else if` chain as nesting (`Init`: a flat five-way `if`) and misses a `for` > `if` > `if` > `if` > `if` in `fuzzyMatchV2Two`. anvil is right in both. |
| function-size | 45 | revive function-length: 50 | The same 42, but anvil skips tests by design. Of its 3 others, two are 81 and 82 lines (anvil counts the signature and brace), one is a `tcell \|\| windows` file golangci-lint doesn't build on macOS. Generated files were anvil-only until it read Go's `// Code generated ... DO NOT EDIT.` |
| exit-in-main | 5 | revive deep-exit: 2 | The same 2, after anvil allowed only `main()` and `init()` as Uber's guide does (it allowed all of `package main`). Its 3 others are in a Windows-only file. |
| no-print, no-panic, no-sleep-in-tests | 15, 3, 6 | forbidigo: 24, 4, 11 | The same, in each rule's scope: forbidigo also flags `package main`'s prints, tests' panics and non-test sleeps, which these rules allow. |
| no-empty-error-check | 0 | revive empty-block: 3 | Not the same check: revive's 3 are empty `for` bodies whose work is in the loop's header. |

Java, on Gson (270 files), against PMD 7.30, outside tests:

| rule | anvil | incumbent | what differs |
| --- | --- | --- | --- |
| no-catch-generic | 15 | AvoidCatchingGenericException, AvoidCatchingThrowable: 15 | The same, after anvil added `NullPointerException`. |
| no-throws-generic | 12 | SignatureDeclareThrowsException: 12 | The same, after anvil left `@Override` methods alone, as PMD does. |
| no-empty-catch | 0 | EmptyCatchBlock: 1 | PMD's is a catch with a comment saying why it's ignored, which Effective Java's Item 77 asks for. anvil allows it, and `ignored` or `expected` as the variable's name, as PMD does. |
| no-print, exit-in-main | 0, 0 | SystemPrintln: 12, DoNotTerminateVM: 0 | PMD's prints are in `main` programs and tests, which the rule allows. |

Bash, against ShellCheck 0.11.0 with its defaults and each project's own
directives, on git (`37b3475`, 1,305 scripts), acme.sh (`f68b606`, 307)
and bash-it (`0191fca`, 338, which runs ShellCheck clean), by file and line
(`bench/incumbents/compare.py`, the results in
`bench/results/2026-12-03-bash-shellcheck.json`):

| rule | semguard | incumbent | what differs |
| --- | --- | --- | --- |
| read-without-r | 111 | SC2162: 111 | The same. |
| local-masks-exit-status | 19 | SC2155: 19 | The same, after semguard left `local -r x=$(cmd)` and `local x=${1:-$(cmd)}` alone, as ShellCheck does. |
| unquoted-destructive-argument | 26 | SC2086 on `rm`, `mv`, `cp`, `chmod` and `chown`: 28 | The same 26. semguard reported 48 until it left alone a variable the script only sets to plain words (`objdir=".git/objects"`, `for kind in "" lf`), as ShellCheck does, read in the function that sets it. ShellCheck's 2: git's `test_when_finished mv midx-backup $FILE`, which runs `mv` later, and `rm $packdir/pack-$pack.idx`, which tree-sitter-bash reads as `$` then `pack.idx`. |
| no-cd-without-check | 50 | SC2164: 41 | The 41, after semguard read `pushd`, `popd` and `mkdir x && cd x` as ShellCheck does, and left `cd ../..` alone. semguard's 9 are a `cd` in a subshell whose status is checked as a whole, which ShellCheck leaves alone: in git-filter-branch.sh, `tempdir="$(cd "$tempdir"; pwd)" &&` makes `tempdir` the directory the script runs in if that `cd` fails, and the script's exit trap removes `$tempdir`. |
| no-backticks | 0 | SC2006: 0 | Fixed: semguard read `"a $(cmd)"` as backticks (8 on acme.sh), since the `$(` token's text takes the space before it. On 1,500 scripts from local checkouts: 11 and 11. |
| for-over-ls, rm-rf-variable-root, test-n-unquoted | 1, 0, 0 | SC2045, SC2115, SC2070: 1, 0, 0 | The same. |
| unquoted-single-bracket-test (off) | 27 | SC2086 in `[ ]`: 28 | Fixed: semguard reported every quoted `[ "$x" ]` (574 on acme.sh). The same 24 now. ShellCheck follows a copy from one variable to another (`_error_level=$NOTIFY_LEVEL_SKIP`, 3) and loses locals a loop sets (git's t2400, 3). Off: the 24 hold numbers and words. |

A rule that makes one of ShellCheck's checks leaves alone what a project told
ShellCheck to (`# shellcheck disable=SC2155` above a command or a script,
RFD0025): bash-it's 8 `local x=$(cmd)` and 5 `read`, each under such a
directive, were semguard's until it read them. Real code set the defaults
of the rules ShellCheck doesn't have: `eval` (82, 65 and 48, nearly all
indirect variables in POSIX sh and a command the user configured) and
`sudo` (15 and 13, in provisioning scripts) are off; `chmod a+w` leaves
tests alone (git's 3 make a scratch file writable to corrupt it), and
`sleep` in a test leaves a loop alone, which is the polling the rule asks
for. ShellCheck doesn't read zsh, so the zsh pack has no incumbent: its
rules are bash's where zsh agrees, and changed with them.

SQL, against Squawk 2.74.0 (the Postgres migration linter) and SQLFluff
4.5.0 with their defaults, on the migrations of Mattermost (`69931fd`, 486
files), supabase/auth (`de07a71`, 78) and cal.com (`ae027bb`, 595), by file
and line (`bench/incumbents/compare.py`, the results in
`bench/results/2026-12-03-sql-squawk-sqlfluff.json`). Each project's runner
wraps a migration in a transaction (morph, but for the 85 files headed
`-- morph:nontransactional`; pop; Prisma 6.16, which sends a migration as
one query), so Squawk is told so (`--assume-in-transaction`) where it does.
Squawk doesn't read a plpgsql `DO` block's body; semguard does, and a
statement there does what the rule says when the block runs it. auth's
migrations are Go templates (`{{ index .Options "Namespace" }}.users`): on
them Squawk reports 647 syntax errors and nothing else, SQLFluff renders none
of the 78, and semguard reads them, as tree-sitter reads around what it
can't. The numbers are of the files pop renders, with the namespace `auth`:

| rule | semguard | incumbent | what differs |
| --- | --- | --- | --- |
| create-index-not-concurrently | 257 | require-concurrent-index-creation: 247 | The same 247, after semguard took `CREATE TABLE IF NOT EXISTS` as creating the table, as Squawk does, and as all 90 of Mattermost's and 28 of auth's tables are created (it reported 130 more on Mattermost and 50 on auth). semguard's 7 more are in `DO` blocks: Mattermost's 000075 rebuilds `uploadsessions`' index in one. Its other 3 are on 2 tables Mattermost creates as `teammembers` and `scheduledposts` and indexes as `TeamMembers` and `ScheduledPosts`: PostgreSQL folds an unquoted name's case, and so does Squawk, but semguard's Datalog compares names as they're written. |
| add-foreign-key-without-not-valid | 122 | adding-foreign-key-constraint, constraint-missing-not-valid: 120 | The same 120, after semguard read `ADD FOREIGN KEY` without a name (23 in cal.com), `ADD COLUMN ... REFERENCES`, and a `VALIDATE CONSTRAINT` in the migration that added it `NOT VALID` (auth's 20250904133000: in one transaction, the first statement's lock is held while the second reads every row), and left alone a table the same migration creates (172 on cal.com). semguard's 2 more are in `DO` blocks. |
| add-column-not-null-without-default | 9 | adding-required-field: 9 | The same, after semguard took a `SERIAL` column's sequence as its default. |
| no-column-type-change | 86 | changing-column-type: 50 | The same 50. semguard's 36 more are in `DO` blocks, among them Mattermost's 000217, which widens `posts.message` only on a new server, as its comment says why: on one with data, it "forces a rebuild of idx_posts_message_txt, which takes hours on large installations". |
| no-rename-in-migration | 21 | renaming-column, renaming-table, renaming-object: 61 | The same 18, after semguard read `ALTER TYPE`, `ALTER VIEW` and `RENAME VALUE`. Squawk's 43 more are cal.com's `ALTER INDEX ... RENAME`, which semguard leaves alone: code doesn't name an index. semguard's 3 more are in `DO` blocks. |
| prefer-timestamptz, no-char-n | 217, 2 | prefer-timestamptz, ban-char-field: 215, 2 | The same; semguard's 2 more are in a `DO` block. |
| no-drop-column, no-drop-table | 165, 119 | ban-drop-column, ban-drop-table: 161, 119 | The same; semguard's 4 more are in `DO` blocks. |
| no-select-star, no-equals-null | 1, 2 | SQLFluff AM04, CV05: 1, 2 | The same, after semguard left alone a `*` the query around it narrows (`count(*)`, a subquery, a `WITH` query) or a function's body reads into a record, as AM04 does (77 more on Mattermost, 7 on auth and 11 on cal.com). auth's 2 are `constraint "resource_id not empty" check (resource_id = null or char_length(resource_id) > 0)`, which lets an empty string through: `= null` is never true, and a check that's null passes. |

Squawk's checks no rule makes are taste (prefer-text-field, 466 on
Mattermost; prefer-bigint-over-int, 350 on cal.com; prefer-identity,
prefer-robust-stmts), lose no data (ban-drop-constraint, ban-drop-view,
ban-drop-type, ban-drop-function, ban-drop-default, ban-drop-not-null), or
ask every migration for the same two lines (require-lock-timeout and
require-statement-timeout: 393 of Mattermost's and 516 of cal.com's). Three
are lock hazards a rule should make: `DROP INDEX` without `CONCURRENTLY`
(123, 8 and 33), `SET NOT NULL` (1, 1 and 18) and a name longer than the 63
bytes PostgreSQL keeps (7 on cal.com). SQLFluff's other codes are layout and
style. Rules neither has: create-table-without-primary-key finds 6 (cal.com's
5, of which Prisma's own upgrade to 6.7 later keyed 2, and a Mattermost
table with only a unique column); `UPDATE` and `DELETE` without `WHERE`
leave migrations alone (a backfill sets every row on purpose, 17 of 17 on
cal.com and Mattermost); comment-restates-code leaves alone Prisma's labels
(`-- CreateTable`, 1,236 of cal.com's 1,239). A frontend no longer emits a
node tree-sitter made up to recover from an error (`MISSING`): auth's
templates made 4 `TRUNCATE`s where none is written.

YAML, against zizmor 1.33.1 (GitHub Actions' security linter) and actionlint
1.7.12 on the workflows of ruff (`efac287`), workers-sdk (`2e19c17`), node
(`9873287`), workerd (`d37a9a3`), Kibana (`5f8773b`) and cloudflare-docs
(`9fa52fe`); against kube-linter 0.8.3 on the manifests of kube-prometheus
(`40d2b5f`), kubernetes/examples (`22934a0`), microservices-demo (`c7cb6d5`)
and ingress-nginx (`dbb11b9`); and against yamllint 1.38.0 on all ten, by
file and line (the results in
`bench/results/2026-12-03-yaml-zizmor-actionlint-yamllint-kubelinter.json`).
zizmor runs at each project's root with its regular persona, so a project's
`.github/zizmor.yml` and `# zizmor: ignore[...]` apply, and the yaml rules
read the same comments. kube-linter, given a directory with a
`kustomization.yaml`, reads only what that lists, so it's given every file;
it reports an object, which the comparison puts on the object's line it's
about. The workflows of 41 local checkouts (286 workflows) are a second
check on zizmor's:

| rule | semguard | incumbent | what differs |
| --- | --- | --- | --- |
| gha-input-injection | 16 | zizmor template-injection on `inputs.*`: 16 | The same 16, after `L:text_line` kept a line past 200 bytes (workerd's release workflow pastes `${{ inputs.patch }}` at byte 200 of an `echo`), and the rule left alone an input that's only compared (`${{ inputs.upload-reports == 'true' && 'upload-results' \|\| '' }}` pastes one of two words). On the 41 checkouts, 20 and 21: zizmor's is Kibana's `github.event.inputs.setup_template`, a `choice` input, which zizmor leaves alone as `inputs.setup_template` and reads as any text through `github.event.inputs`. |
| gha-template-injection | 0 | zizmor template-injection on `github.event.*` and `github.head_ref`: 2; actionlint's untrusted inputs: 0 | zizmor's 2 are microservices-demo's `${{ github.event.workflow_run.head_sha }}`, a commit's hash. zizmor marks every string of an event's payload as anyone's to write; the rule names what a stranger writes: titles, bodies, branch names, commit messages, labels. On the 41 checkouts zizmor's other is a login and a comment's URL (`github.event.comment.user.login`, `html_url`), which GitHub writes in letters, digits and hyphens. It also reports `github.actor` (1), a login, and `github.ref` (3), which a pull request can't name: it's `refs/pull/N/merge`. |
| gha-unpinned-action | 47 | zizmor unpinned-uses, on actions that aren't GitHub's: 47 | The same 47, after the rule read `# zizmor: ignore[unpinned-uses]` (ruff's six `@main`) and left alone a job whose `if:` is `false` (workerd's CodSpeed job, "temporarily disabled"). On the 41 checkouts, 160 and 160. zizmor also asks GitHub's own actions (`actions/checkout@v7`) for a hash, 353 there; the rule lets them name a tag. |
| gha-pull-request-target-checkout | 2 | zizmor unsafe-checkout: 2 | The same 2, `allow-unsafe-pr-checkout: true` in workerd's and microservices-demo's. Since July 2026 actions/checkout refuses a fork's code in a `pull_request_target` or `workflow_run` workflow unless a step sets that (v3.7, v4.4, v5.1, v6.1 and v7), so the rule leaves alone a checkout by those, a major tag or a commit whose comment names one, and still reports one by an older commit, which zizmor doesn't. A job that admits only pushes (`github.event.workflow_run.event == 'push'`, cloudflare-docs' snapshot upload) is left alone. On the 41 checkouts zizmor's 1 more admits one author (`github.event.pull_request.user.login == github.repository_owner`). `github.actor ==` is no guard: it's whoever acted last, which a fork's author can make Dependabot (zizmor's bot-conditions). |
| gha-if-always-true | 6 | zizmor unsound-condition: 6 | The same 6, ingress-nginx's `if: \|` and `(needs.changes.outputs.lua == 'true') \|\| ${{ ... }}`: GitHub pastes the expression into the text, and any text is true, so every one of its lint and test jobs runs on every change. |
| no-latest-tag | 84 | kube-linter latest-tag: 83; zizmor unpinned-images, in workflows: 2 | The same 81, after the rule read an image named without a tag (`image: nginx`) as `:latest`, where a container runs from it (a pod's containers, a Compose or Actions service, an Actions job's `container:`). kube-linter's 2: a kind patch that names no image, and `<YOUR-CONTAINER>`, a placeholder. semguard's 3 are in objects kube-linter can't decode and skips: an `extensions/v1beta1` DaemonSet, a pod with `lun: <ADD LUN ID Here>`, and ingress-nginx's vouch-proxy Deployment, whose env sets `value: true` (and runs `:latest`). microservices-demo's 12 are skaffold's names (`image: adservice`), which skaffold tags as it deploys; both report them. zizmor's 2 are the same 2 `container: image: semgrep/semgrep`. |
| k8s-privileged | 22 | kube-linter privileged-container, privilege-escalation-container, host-network, host-pid, host-ipc: 17 | The same 17, after the rule read `hostPID` and the like only in a pod's spec (a PodSecurityPolicy's, 3 in kubernetes/examples, lets pods ask). semguard's 5 are in `extensions/v1beta1` DaemonSets, which kube-linter doesn't know. |
| universal-duplicate-map-key | 5 | yamllint key-duplicates: 5 | The same. |
| no-boolean-yes-no | 2 | yamllint truthy: 188 | yamllint's 188 are every workflow's `on:`, which GitHub reads as the key `on`, so the rule leaves it alone. semguard's 2 are node's `codecov.yml` (`project: off`), which node's `.yamllint.yaml` allows (`allowed-values: ['true', 'false', 'on', 'off']`): semguard reads a linter's directives in a file, not its configuration. |

zizmor's other audits are the trigger itself (dangerous-triggers, 57 on the
41 checkouts: the rules report what makes `pull_request_target` dangerous, a
checkout of the pull request and text pasted into a script), a guess (artipacked,
206, low confidence: every checkout that keeps its token, which leaks only if
a later step uploads the checkout), advice (self-repository's `$/` for `./`,
105; adhoc-packages, 29; superfluous-actions; dependabot-cooldown), or a
repository's settings, which no file shows (excessive-permissions' default
permissions, 98). A rule should make five: write permissions at the top of a
workflow of several jobs (27 high), caching in a release workflow
(cache-poisoning, 22), writes to `GITHUB_ENV` in a `pull_request_target`
workflow (github-env, 9), `secrets: inherit` (7 in ingress-nginx), and `github.actor`
compared with a bot's name (3, though workers-sdk's also compares
`github.event.pull_request.user.login`, which can't be faked). actionlint
checks that a workflow is valid: its syntax, its expressions' types, runner
labels, actions' inputs, and its scripts with ShellCheck; its untrusted-input
check found nothing on any of the ten. yamllint's other codes are layout;
kube-linter's other default checks are hardening (resource requests, a
read-only root filesystem, non-root users, anti-affinity). Rules neither has:
gha-curl-pipe-shell found none; no-http-url leaves alone a host inside the
cluster or the machine (11 of its 14 findings were `*.svc` and names without
a dot), which leaves a public address, an example page and an RFC 3161
timestamp server, which is plain HTTP by design; no-deep-nesting is off,
since a Kubernetes container is six mappings down (14,759 findings in
kube-prometheus). Pairing every two of a mapping's keys made
universal-duplicate-map-key take 717 of Kibana's 992 ms; it pairs keys of
the same shape now (62 ms). On a laptop shared with other work, semguard's
median wall clock was 60 to 948 ms a project, zizmor's 181 to 596 (one core),
actionlint's 42 to 2,206, yamllint's 497 to 7,421 and kube-linter's 280 to
451; semguard checks on every core, and its CPU time, 267 to 1,597 ms, is
more than zizmor's.

Make, against checkmake 0.3.2 with its defaults, on the makefiles of git
(`566b699`, 20 files), PostgreSQL (`7f81519`, 342), Redis (`d2fba1f`, 19)
and Prometheus (`d6f5062`, 4), by file and line (the results in
`bench/results/2026-12-03-make-checkmake.json`). checkmake reports a target,
not a line, so the comparison puts phonydeclared's and minphony's on the
target's first rule, where the rule reports it:

| rule | semguard | incumbent | what differs |
| --- | --- | --- | --- |
| missing-phony | 31 | phonydeclared, minphony: 521 | The same 25, after the rule reported a target once, not at each of its rules (git's `all::` at Documentation/Makefile:2 and :265), and left alone a makefile whose `.PHONY` may be in another (it reported 32 on git and 330 on PostgreSQL). semguard's 6 have recipes, which phonydeclared never reports, though a `build/` directory or a `test` script makes such a target do nothing: PostgreSQL's makefiles for a make that isn't GNU's (`all check install ...:`, which say to run `configure` or GNU make), Redis's hiredis `coverage` and TRE `check`, and Prometheus's mixin `fmt` and `lint`, whose `.PHONY` names only `jb_install`. Of checkmake's 496 more, 183 name files (`fpconv_dtoa.o: fpconv_dtoa.h fpconv_dtoa.c`, `$(cmds_txt): cmd-list.made`, a rule that adds prerequisites), and 92 aren't rules: a target's variable (`technical/%.html: ASCIIDOC_EXTRA += ...`, 38), a line continued with `\` (`jsonpath_yyerror:4 \`, 51) and a recipe's URL (3). 216 are in makefiles whose `.PHONY` may be in another: 192 include one, as 298 of PostgreSQL's include `src/Makefile.global`, which lists the standard targets, and 24 are `.mk` files, which only another makefile reads. A rule reads one file, so it leaves those alone, and misses the few that are phony nowhere (git's templates/Makefile `all::` and `clean:`). checkmake's other 5 are names the rule doesn't know don't name files: git-gui's `update-po::` and hiredis's `dynamic`, `static`, `pkgconfig` and `examples`. |

checkmake's other checks are taste: minphony also asks every makefile for
`all`, `clean` and `test` (338 findings on PostgreSQL), uniquetargets
reports a target with two rules, which make merges (a rule that only adds
prerequisites, `::` rules; two recipes only under different conditionals, 10,
and PostgreSQL's two `%.svg.tmp` pattern rules), and maxbodylength a recipe
over 5 lines. Rules checkmake doesn't have: cd-on-its-own-line,
rm-rf-variable-root, no-curl-pipe-sh and no-sudo-in-recipe find none on the
four; no-eval-call is off, since all 39 of its findings are GNU make's
generated rules and computed-once variables, written on purpose, and so is
no-shell-call (232). semguard's median wall clock was 26 to 121 ms a
project, checkmake's 14 to 39: a makefile is small, and semguard's cost is
a file's facts, not its rules.

TOML, against taplo 0.10.0 (`taplo lint`, schemas off, with a project's
`taplo.toml`) and cargo-deny 0.22.2 (`check bans` at each Cargo workspace,
with its `deny.toml`, and again with `wildcards = "deny"`), on cargo
(`6689a7e`, 670 files), codex (`75df509`, 198), uv (`68d13fb`, 401) and
toml-test's 785 valid and invalid documents (`96fd088`), by file and line
(the results in `bench/results/2026-12-03-toml-taplo-cargo-deny.json`).
taplo marks a conflict's later key (`^^^ duplicate key`) or its earlier one;
the comparison puts it on the later, where the rule reports it:

| rule | semguard | incumbent | what differs |
| --- | --- | --- | --- |
| no-duplicate-keys | 65 | taplo conflicting keys, expected table, expected array of tables: 69 | On toml-test; on cargo, codex and uv both find none. The same 61, after the rule read each way TOML writes a key twice: two pairs, a key and one that starts with it (`a.b = 1`, `a.b.c = 2`), a header twice, a header of a table a pair above defines. It was no-duplicate-table, which compared headers and found 4. semguard's 4: taplo says nothing of `[dependencies]` written twice after `[dependencies.foo]`, nor of `[a]` twice after `[a.b]`, which toml-test calls invalid, and it stops at a line before the other 2 that isn't TOML. taplo's 8: 4 are each key of a table written twice, which it reports again after the header, and 4 are a quoted or escaped key that names a bare one (`"spelling"` and `spelling`, `"\u0061"` and `a`): the rule compares keys as they're written. |
| no-wildcard-version | 1 | cargo-deny wildcards: 1, with `wildcards = "deny"` | The same, codex's `openssl-sys = "*"`, which codex's deny.toml allows (`wildcards = "allow"`), so cargo-deny as codex runs it reports none. The rule reported 3 more on cargo, a mock standard library under tests/, until it left a test's manifests alone: cargo-deny reads a workspace's crates. Its `wildcards` also counts a path dependency without a version in a crate that may be published; the comparison counts its `*`s. |

git-dependency-without-rev has no incumbent: cargo-deny's `sources` allows or
denies a git source, and asks for no revision. It finds none on the three
(cargo's 10 were `cargo add`'s expected output, under tests/). taplo's other
errors are a document that isn't TOML: cargo's 2 test manifests, uv's 4 in
`ruff.toml`, an inline table over several lines, which TOML 1.1 allows and
taplo, TOML 1.0's, doesn't, and toml-test's 584, which semguard reads around.
cargo-deny's others are Cargo.lock's (a crate at two versions, 8 and 102) or
its own configuration's. Off: unpinned-build-backend (32 on uv, all in its
test/ packages) and no-deep-inline-table (1 and 17). semguard's median wall
clock was 93 to 137 ms a project, taplo's 62 to 95, and cargo-deny's 713 to
7,242, which resolves the workspace's dependencies first.

JSON, against Biome 2.6.9 (`biome lint`, its recommended rules), on
JSON-Schema-Test-Suite (`e2a68a1`, 100 files), VS Code (`911bb1f`, 1,078),
Rocket.Chat (`9211f6c`, 446) and Grafana (`1248108`, 1,305), by file and line
(the results in `bench/results/2026-12-03-json-biome.json`). None of the four
runs Biome, so it's given a configuration that reads what they write:
comments and trailing commas (VS Code's JSON is JSONC), and files over its 1
MiB. Biome marks a key's first pair; the comparison puts it on the later,
where the rule reports it:

| rule | semguard | incumbent | what differs |
| --- | --- | --- | --- |
| no-duplicate-keys | 6 | noDuplicateObjectKeys: 6 | The same 6, five of Rocket.Chat's tsconfigs that set `rootDir` twice and a Grafana test dashboard (`"list": null`, then `"list": [...]`), after the rule compared keys whole: it read a key with an escape as the two sides of it (`"foo\"bar"` as `foo` and `bar`), and reported 27 on the test suite, where semguard exited 1 in the speed benchmark. |

Biome has no rule for the rest. no-wildcard-version finds 2 (`"rollup":
"*"`, `"@types/bun": "latest"`), after it left `peerDependencies` alone (77
of 78 on Rocket.Chat and Grafana, a monorepo's packages each working with
the app's version of the others); package-json-install-scripts 1, VS Code's
Copilot `postinstall`; tsconfig-strict-off 4, three test tsconfigs with
`noImplicitAny: false` and Rocket.Chat's apps package. Off: no-http-url,
whose 1,003 lines are links (components' `documentationURL`s, translations'
help text, dashboards, test data), none a URL a tool fetches, and
no-deep-nesting (83,618 on Grafana's dashboards). Of the universal rules,
invisible-unicode finds 3, 112 and 8, after it left alone the zero-width
spaces Thai, Lao and Khmer write between words (Rocket.Chat's were 428): the
rest are two zero-width spaces a translation tool left in some 30
languages (`"Alias ​​Set"`), a kaomoji's U+FEFF (19), and Grafana's test data
about BOMs. hardcoded-secret finds none, after `test-data/` was a test's
(Grafana's 36 were one test key). Biome's 6 parse errors are Grafana's
empty and invalid files: test data, and an empty snapshot committed at a
doubled path. semguard's median wall clock was 59 to 2,225 ms a
project, Biome's 32 to 207; on Grafana's 1.4 million lines semguard took 10
times Biome's CPU time (12.7 s and 1.2 s): it makes facts of every node of
every file, and JSON is all nodes.

### Packs

Each language gets a pack, `packs/<lang>`, with the comment rules every
language pack has (narrated changes, restated code, vague TODOs, banners,
emoji, empty labels, tracker links, commented-out code, legacy scaffolding,
AI vocabulary, em dashes). They are written once and stamped out per
language, so they don't drift. A language's own rules come from what its
community's linters and agent skill files ask, as the other packs' do.

### anvil-check

A grammar is named once, in `each_grammar!` in `anvil-check`'s `grammars`
module: its variant, frontend, id, name, feature and manifests. Two modules
make what they need of the list, so neither depends on the other's
neighbours:

- `grammars` makes the `Grammar` enum (one variant per feature this build
  has), with its ids, names, manifests, syntax relations and sites, and the
  `Grammars` set detection fills. It depends only on the language crates.
- `summarized` makes `Grammar::visit`, the dispatch of a check's work
  (`Analyze`, `Query`, `FileFacts`) to each grammar's frontend, and each
  frontend's `Summarizes`, which ties it to its `Language` in `config` and
  `rules`.

`Language::Grammar(Grammar)` is how config and rules name one. Adding a
language is its crate, one line in `each_grammar!`, and its feature. Swift,
C# and Python keep their own variants for now; moving them into the list is
a later change.

### Size

Each grammar links its parse tables into `anvil`. A grammar's compiled tables
are about 1 to 5 MB, so every language at once would make `anvil` several
times its size (31 MB today). Each language is a cargo feature of `anvil`,
`lang-<name>`. The default set is the languages agents write most, and a
build can add or drop any. The default set is chosen from what each grammar
measures, recorded here as languages are added.

### Comment rules read a paragraph as one comment

Go's doc comments run over lines, and a line in one can start with words a
label is made of: fzf's `// start of the buffer, or 0 while ...` is the second
line of a sentence, not a `// Start of ...` label. `comment-empty-label` now
only fires on a comment line with no comment line just above or below it, in
every pack. To stay cheap it joins only the lines that already read as
labels.

## Testing

Each crate has:

- summary tests on small sources: what it declares, references, imports and
  says;
- a unit test of its `unit` function on its ecosystem's layouts;
- a fixture project under `tests/fixture`, checked end to end with the
  structure pack and its own pack (`packs/<lang>/fixture`, `expected.txt`).

## Alternatives

- **One crate with every grammar behind features.** Fewer crates, but no
  place for a language's own logic, and its ecosystem's quirks would land in
  a shared file. Rejected (leostera: "separate anvil-lang-{lang} crates").
- **Loading grammars at run time** (shared libraries or WebAssembly, as
  editors do). It keeps `anvil` small, but a check would depend on grammars
  installed outside the project, built for the right platform. Compiled-in
  grammars behind features keep a check reproducible.
- **Only the grammar's `tags.scm`.** It doesn't say what imports name or
  which nodes are comments, and not every grammar has one.

## Unresolved questions

- Which languages are in the default build: decided by size and use, as
  they're measured.
- Formats without a program's structure (JSON, YAML, TOML, Markdown, SQL):
  whether a pack of comment and syntax rules is worth a language each.
