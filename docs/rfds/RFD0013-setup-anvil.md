# RFD0013 - setup-anvil: releases and GitHub Actions

- Feature Name: `setup_anvil`
- Status: Accepted (by `leostera`, 2026-11-27, "another important thing to build in this repo is to be able to set it up easily on github actions like a setup-anvil action step")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

Its `base` input and base fetch are removed by
[RFD0015](RFD0015-no-base-revisions.md): the action checks the working tree.
The major-only action tag in the original design below has been retired.
Use `leostera/semguard@v0.7` instead.

## Summary

anvil gets the following:

- **Releases:** a tag `v<version>` builds anvil for Linux and macOS, on
  x86_64 and arm64, and publishes each archive with its SHA-256.
- **An action:** `setup-anvil` (`action.yml` at the root, so
  `uses: leostera/anvil@v0`) installs a release, keeps anvil's home between
  runs, and checks the project: against a pull request's base, so only
  what it adds fails.
- **An output format:** `anvil check --format github` prints each new
  violation as a GitHub annotation and writes a job summary.
- **Its own CI:** anvil tests itself, and checks its own pull requests with
  the action.

## Motivation

The agent plugins check each turn of an agent on a person's machine
(RFD0004). Agents that run in the cloud have no such hook: Copilot's coding
agent, Codex cloud, and the Claude Code action. A person who edits without
an agent has none either. Every change still reaches a pull request, so CI
is where anvil can still check it.

`anvil check --base` already fails only on what a change adds (RFD0003),
which is what a pull request's check should do. What was missing:

- a binary to install, because building anvil takes minutes;
- output GitHub shows on the diff;
- a cache, so a run doesn't analyze every file and the base again.

## Goals

- A workflow checks pull requests with one step after its checkout.
- Installing takes seconds, and checks what it downloads.
- A run after the first reads only the files that changed.
- Violations appear on their lines in the pull request.

## Non-goals

- Windows, and Linux on musl.
- SARIF and code scanning.
- Publishing to crates.io: `anvil-check` embeds `packs/` from outside its
  crate.

## Guide-level explanation

```yaml
on: pull_request
jobs:
  anvil:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - uses: leostera/anvil@v0
```

| input | default | |
| --- | --- | --- |
| `version` | `latest` | a release tag, `v0.1.0` |
| `check` | `true` | run `anvil check --format github`; `false` only installs |
| `base` | a pull request's base, else none | the revision a violation must be new against; `none` checks everything |
| `args` | | more arguments to `anvil check` |
| `working-directory` | `.` | where to check |
| `cache` | `true` | keep anvil's home between runs |
| `token` | `github.token` | one that can read anvil's releases |

A violation the change adds is an annotation on its line:

```text
::error file=src/lib.rs,line=6,title=rust/no-dbg::No `dbg!` left in code.%0AMacro: std::dbg
::warning file=src/lib.rs,line=2,title=rust/no-unwrap::`unwrap` outside tests: ...%0AS: demo::f
2 violations (1 error, 1 warning) from 43 rules, in 277ms.
```

The job summary has the same line and a table: severity, rule, where, what
it bound. An error fails the step, as `anvil check` exits 1.

Outside Actions, `scripts/install.sh [VERSION] [DIR]` installs a release.

## Reference-level explanation

### Architecture and boundaries

- `.github/workflows/release.yml`:
  - **Trigger:** a `v*` tag. It fails if the tag isn't `v` followed by the
    workspace's version.
  - **Builds:** `cargo build --release --locked` for four targets:
    - `x86_64-unknown-linux-gnu` on ubuntu-22.04, so the binary runs on
      glibc 2.35 and later;
    - `aarch64-unknown-linux-gnu` on ubuntu-22.04-arm;
    - `aarch64-apple-darwin` on macos-15;
    - `x86_64-apple-darwin`, cross-built on macos-15.
  - **Archives:** `anvil-<target>.tar.gz` (the binary and the README), each
    with a `.sha256`. The names don't include the version, so
    `releases/latest/download/<archive>` always names the newest.
  - **Publishing:** one job collects the archives and runs
    `gh release create --generate-notes`.
- `scripts/install.sh`:
  - It picks the target from `uname`.
  - **Downloads:**
    - with `gh` and a token, it downloads with `gh release download`,
      which a private repository needs;
    - otherwise, it uses `curl` from the public URL;
    - `ANVIL_DOWNLOAD_URL` points it at another host.
  - It refuses an archive whose SHA-256 isn't the release's, then installs
    `anvil` to the directory it was given.
- `scripts/check.sh` runs `anvil check --format github`, with `--base`
  when there's a base. A shallow checkout (`actions/checkout`'s default)
  doesn't have the base commit, so it fetches that one commit with
  `git fetch --depth=1 origin <sha>`: `--base` reads only its tree.
- `action.yml`, a composite action:
  - **Install:** it runs `install.sh` into `$RUNNER_TEMP/anvil/bin`, adds
    that directory to `PATH`, and sets `ANVIL_HOME` to
    `$RUNNER_TEMP/anvil/home`.
  - **Outputs:** `version` and `path`.
  - **Cache:** with `cache: true`, the home is saved under
    `anvil-<os>-<arch>-<version>-<sha>`, and the newest matching
    `anvil-<os>-<arch>-<version>-` is restored. A cached home is never
    used by another version of anvil. When the action checks, it restores,
    checks, saves even if the check failed (the run after a fix is the one
    that needs it), then fails with the check's exit code. When it only
    installs, `actions/cache` saves at the job's end.
- `anvil check --format github` (`render::github`, `render::github_summary`):
  - **Annotations:** each new violation becomes `::error` or `::warning`,
    with `file`, `line` and the rule as `title`. The message is the rule's
    summary and what it bound, escaped as workflow commands need.
  - **Footer:** the same as the human format's.
  - **Job summary:** when `GITHUB_STEP_SUMMARY` is set, it appends the
    footer and up to 200 rows. `anvil_cache::github_step_summary` reads
    the variable, because `anvil_cache::home` is where anvil reads its
    environment.
- `.github/workflows/ci.yml`:
  - fmt, `clippy -D warnings` and `cargo test --locked` on ubuntu and
    macOS;
  - an `anvil` job that is the checkout and `uses: ./`.

### Lifecycle and failure semantics

- `CI` is set on every runner, so `anvil check` runs in its own process
  and starts no server (RFD0002).
- A missing release, archive or checksum fails the step with what was
  missing. A checksum that doesn't match fails with both sums.
- A base that `origin` doesn't have fails the step with an annotation
  saying so.
- The `anvil` job in anvil's own CI runs the latest release, not the pull
  request's build: the tests already check anvil with its own build
  (`self_check.rs`). The job tests the action, and that a released anvil
  accepts the pull request's `anvil.toml` and rules.

### Invariants

- `tests/cli.rs` checks the annotations and the job summary for a
  project's errors and warnings.
- `actionlint` accepts the workflows and `action.yml`, and `shellcheck`
  accepts `install.sh`.

### Validation

- `check.sh` was run in a `--depth 1` clone of a two-commit repository:
  it fetched the base and reported only the violation the second commit
  added. With `none` it reported both, and an unknown base failed with an
  annotation.
- `install.sh` was run against a local copy of a release
  (`ANVIL_DOWNLOAD_URL=file://...`) for `latest` and for a tag. It also
  refused a corrupted archive and a release that doesn't exist.
- The workflows have not run yet. That needs the repository pushed and a
  first tag.

## Drawbacks

- **Private repository:** anvil's repository is private. Until it's
  public, only workflows with a token that can read it can install a
  release (`token:`), and other users' workflows can't use
  `uses: leostera/anvil@v0` at all.
- **x86_64 macOS** is cross-built and never run in CI.
- **Release cost:** each release runs four builds, two of them on macOS
  runners, which cost more minutes.

## Rationale and alternatives

- **cargo-dist.** It generates release workflows and installers for many
  targets. But it owns the workflow it generates, and anvil needs four
  targets and one archive format, which forty lines do.
- **Build from source in the action** (`cargo install --git`). It needs no
  releases, but takes minutes per run, and a Rust toolchain on the runner.
- **A separate `setup-anvil` repository.** That's the usual layout for
  actions, but releases and the action would then have to be kept in step
  across two repositories. `leostera/anvil@v0` is just as short.
- **SARIF.** Code scanning shows alerts across pull requests, but it needs
  the security-events permission, and on private repositories GitHub
  Advanced Security. Annotations work everywhere.

## Prior art

- `dtolnay/rust-toolchain`, `taiki-e/install-action` and
  `astral-sh/setup-uv` install a prebuilt tool, checked against its
  checksum, in one step.
- ESLint, ruff and clippy print GitHub annotations, natively or through a
  formatter.

## Unresolved questions

- Should the repository go public, so other people's workflows can use the
  action?
- Should the action also comment on the pull request with the summary?

## Future possibilities

- `--format sarif` for code scanning.
- musl and Windows builds.
- Releases signed with build-provenance attestations
  (`actions/attest-build-provenance`), which `install.sh` checks with
  `gh attestation verify`.
