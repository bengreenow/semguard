# bench

The question: is `anvil check`, the operation pi-anvil runs twice per agent
run, fast enough on a large workspace for every run, or does anvil need
`anvil server` (RFD0001, "Future possibilities") to keep the graph warm?

The target: a cached check of a large workspace in about 200 ms of wall time,
so checking a run costs less than the model's first token.

## What a run measures

`run.ts` runs `anvil check --format json` as a process, the way pi-anvil
does, on each target and in each scenario, several times:

| scenario | the state of the check |
|---|---|
| `cold` | an empty `ANVIL_HOME`: every file is parsed |
| `cached` | the warm cache and an unchanged tree: every file is a stat hit |
| `worktree` | a copy of the tree at a new path: no stat index, every file's content cached |
| `edit` | one line appended to one file: one file parsed |

Before each point it runs one unmeasured check into a fresh cache. It
records the wall time (`process.hrtime` around the process), max RSS (from
`/usr/bin/time`), anvil's own stage timings, the file counts and a digest
of the violations, which must not change between scenarios of one tree.

The targets are anvil itself, ripgrep and rust-analyzer, each pinned to a
revision in `run.ts`. Targets without an `anvil.toml` get one that points at
`bench/rules`.

## Run it

```sh
cargo build --release
node bench/run.ts --label baseline             # every target and scenario, 5 runs each
node bench/run.ts --target rust-analyzer --scenario cached --runs 10
node bench/report.ts bench/results/<run>.json  # tables from the data
```

The first run clones the targets into `bench/.targets/`. Results go to
`bench/results/<time>-<label>.json` after every point.

## Caveats

These are local numbers from one laptop: they say what one person's check
costs, not what a CI machine's does. A scenario's runs are sequential and
share the page cache, so `cold` is a cold anvil cache, not a cold disk.
