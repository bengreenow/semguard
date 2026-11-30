# RFD0020 - A turn reads only what changed

- Feature Name: `a_turn_reads_what_changed`
- Status: Accepted (by `leostera`, 2026-11-30, "go!")
- Author: `leostera`
- Start Date: `2026-11-30`
- Updated: `2026-11-30`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

RFD0019 made an agent's turn cost what its edit changed, file by file.
Every turn still did three things for the whole project: it listed every
directory, it resolved every name in every file, and on a project with any
TypeScript in it, it ran every project rule through datafox's slowest
evaluator. On Django, those were most of a 652 ms edit turn, and Ruff checks
all of Django in 155 ms.

Four changes, each measured on its own:

1. A check lists each directory once, whichever frontends walk it, and
   lists a directory's subdirectories at once.
2. In `anvil server`, a check after another uses the last check's listing
   of a directory whose `stat` vouches for it, as it already does for a
   file's contents.
3. Project rules are evaluated in memory when the fact database holds the
   lesser part of what they read.
4. In `anvil server`, Swift, C#, Python, Go and Java replay what the last
   check resolved of every file whose key still holds, as Rust does since
   RFD0007.

anvil also picks up datafox `18f742e`, whose in-memory evaluation is 2–3
times faster (its own session's work).

On mac_studio, with every project configured as `anvil init` configures
it, and the same violations everywhere, Django's edit turn goes from 652 ms
to 219 ms and its reused answer from 129 ms to 27. Gson's edit turn goes
from 54.5 ms to 36.9, Alamofire's from 46.9 ms to 39.2 and Polly's from
60.3 ms to 51.2.

## Motivation

The public comparison (`bench/defects.ts`) times a tool's run after one
edit, with whatever the tool keeps between runs: anvil's server, Clippy's
target directory, ESLint's cache. anvil was ahead everywhere but Python:
25 ms against Ruff's 15 on httpx, 1.09 s against 155 ms on Django.

Django is 3,052 files in 3,273 directories. A profile of its edit turn in
the server, with every summary in memory, showed where the time went:

| Stage | Time | What it did |
| --- | --- | --- |
| `python.load` | 87–136 ms | listing every directory, twice (Python's walk and TypeScript's) |
| `python.resolve` | 123 ms | resolving every name of every file |
| `evaluate` | 97 ms | project rules, streamed over memory and the database |
| `library` | 73 ms | the packs' helper relations, the same way |

`__open_nocancel` alone was 27% of the server's samples. None of this
depends on what the edit changed.

## How it's measured

`bench/turns.py` (RFD0019) compares two builds, each on its own copy of
each project with its own server, and checks that they find the same
violations. Two things changed in it:

- **Django** is a target: 3,052 files, where whatever a turn does for
  every file shows. Its edited file is `django/utils/text.py`.
- **Each target is configured as `anvil init` configures it**: its
  languages' packs and `structure`. Until now each had only its language's
  pack, so no project rule ran on most of them, and a user's check runs
  them.

Stages come from `stages.py` (the report's `stages_ms`, median of 7 edit
turns). Timings are from mac_studio unless they say otherwise.

## The changes

### A directory listed once

Each frontend walked the tree on its own, and each walk listed every
directory, one after another. `Inputs` now keeps each listing for the rest
of the check, and the walk lists a directory's subdirectories with rayon.
Both callers sort what the walk finds, so its order doesn't matter.

### A listing its `stat` vouches for

A directory's `stat` changes when an entry is added, removed or renamed in
it, as a file's does when its contents change. So `Inputs::entries` now
takes the directory's `stat` before listing it, and records both. A check
built with `Inputs::after(&last)` (the server's, after its first) uses the
last check's listing of a directory whose `stat` is the same and older than
the racy window, without listing it. The window is the one files use: a
directory changed in the two seconds before the last check started is
listed again.

`Inputs::changed`, which decides whether a kept report can be reused, looks
at a directory the same way: a `stat`, and a listing only if the `stat`
can't vouch for it. A reused answer on Django went from 129 ms to 27.5 ms.

The watcher still only starts checks early. It isn't trusted to say what
changed: an event can be late or lost, and a `stat` can't be.

### Rules in memory

A project with any TypeScript in it has a fact database (RFD0004), and the
store then ran every project rule through datafox's streaming evaluator,
over memory and the database together. Django's database holds 2,000 rows
of its admin's JavaScript; its memory holds 544,000 of Python. The
streaming evaluator asks for facts one request at a time, through a tokio
channel, and is many times slower than the in-memory one.

The store now reads the database's rows of the relations the rules read
into memory when the database holds no more of them than memory does.
Reading them then costs no more than converting the facts in memory
already did, and every rule is evaluated in memory. Where the database
holds most of them, as on zod, the rules read it as they go, as before.
The answers are the same either way: the two parts hold different facts,
and the in-memory relation is both parts, end to end.

### Resolving only what changed

`anvil_lang::resolve` is the resolver of Swift, C#, Python, Go and Java. A
file's references depend on the file and on what every file of its
language declares. RFD0007's replay, generalized:

- **The key** of a file is the digest of its name, its content, the
  language's units, and every file's name, unit and *interface*.
- **A file's interface** is the digest of its declarations (kind, name,
  parent, namespace) and imports (path, alias, `static`, level), without
  their lines. That is everything `place` and the three `Scopes` read of
  another file: C#'s namespaces, Python's re-exports, Swift's, Go's and
  Java's units. It's kept with the file's entry and reused while the
  file's content is the same, so a turn computes it only for the files it
  changed.
- **An entry** records each reference resolving the file added, with its
  ends as their offset among the symbols the language's units and files
  were placed as, or as an external path. While every file declares the
  same, placing them adds the same symbols in the same order, so an offset
  names the same symbol in another check's graph. Replaying an entry adds
  its references, and looks no id up.
- **Entries live in the server's memory**, handed from one check to the
  next through the file cache's memory (`FileCache::{left, leave}`), never
  on disk. A check in its own process resolves everything: reading and
  writing what 3,000 files resolved to would cost about what resolving
  them does.

A body edit, or a line added above a declaration, changes one key: every
other file is replayed. A new declaration, a removed one, a new file or a
changed import changes every key, and everything is resolved again, as
before. Finer keys would need to know which files each name was looked up
in; RFD0007 turned that down for Rust, since a missed dependency gives a
wrong answer rather than a slow one, and the same holds here.

`crates/anvil-lang-{python,csharp,swift}/tests/replay.rs` hold the
invariant: after a body edit, a moved declaration, a new one another file
calls, a removed one still called and a changed import, a replaying check
has every fact a check resolving everything has, and replays as many files
as it should.

## Results

Medians of 9 alternating runs on mac_studio, wall time of the client
process. Every pair found the same violations on every project.

The walk and datafox `18f742e`, `9b196d0 → 19c12fb`, each project with its
language's pack only:

| Project | Cold | Edit turn | Reused turn | Server memory |
| --- | --- | --- | --- | --- |
| Alamofire | 111.7 → 89.2 ms | 44.8 → 40.2 ms | 12.5 → 12.3 ms | 117 → 87 MiB |
| Polly | 229.4 → 214.9 ms | 54.7 → 57.7 ms | 15.5 → 15.6 ms | 171 → 167 MiB |
| ripgrep | 163.4 → 143.9 ms | 81.2 → 74.5 ms | 10.2 → 10.2 ms | 164 → 132 MiB |
| zod | 167.3 → 148.5 ms | 125.7 → 116.7 ms | 22.7 → 23.3 ms | 266 → 249 MiB |
| fzf | 136.3 → 118.2 ms | 106.9 → 101.4 ms | 9.2 → 8.7 ms | 110 → 72 MiB |
| Gson | 145.0 → 124.8 ms | 53.4 → 49.0 ms | 12.8 → 12.5 ms | 114 → 77 MiB |
| httpx | 47.6 → 36.8 ms | 24.3 → 25.0 ms | 10.3 → 10.4 ms | 117 → 64 MiB |

Listings and rules in memory, `19c12fb → 53011c8`, each project as `anvil
init` configures it:

| Project | Cold | Edit turn | Reused turn |
| --- | --- | --- | --- |
| Alamofire | 94.8 → 100.8 ms | 46.9 → 40.3 ms | 12.1 → 8.9 ms |
| Polly | 224.9 → 220.0 ms | 60.3 → 58.9 ms | 14.9 → 12.7 ms |
| ripgrep | 145.2 → 149.3 ms | 77.3 → 76.2 ms | 9.6 → 9.8 ms |
| zod | 158.1 → 149.7 ms | 142.2 → 140.8 ms | 23.1 → 22.4 ms |
| fzf | 120.6 → 125.2 ms | 104.3 → 104.2 ms | 8.8 → 8.4 ms |
| Gson | 131.2 → 133.6 ms | 54.5 → 50.4 ms | 12.7 → 8.9 ms |
| httpx | 38.7 → 37.9 ms | 25.8 → 26.9 ms | 10.2 → 10.2 ms |
| Django | 742.6 → 739.6 ms | 651.9 → 333.7 ms | 128.9 → 27.5 ms |

Resolving only what changed, `53011c8 → 6767e46`:

| Project | Cold | Edit turn | Reused turn |
| --- | --- | --- | --- |
| Alamofire | 101.0 → 99.7 ms | 40.9 → 39.2 ms | 8.6 → 8.6 ms |
| Polly | 222.9 → 223.0 ms | 58.3 → 51.2 ms | 12.8 → 13.1 ms |
| ripgrep | 150.8 → 150.3 ms | 76.5 → 76.9 ms | 10.2 → 10.3 ms |
| zod | 146.4 → 150.8 ms | 142.5 → 140.8 ms | 22.7 → 22.3 ms |
| fzf | 119.8 → 123.4 ms | 102.6 → 102.9 ms | 8.4 → 8.4 ms |
| Gson | 133.9 → 133.4 ms | 49.3 → 36.9 ms | 8.6 → 8.6 ms |
| httpx | 38.0 → 39.3 ms | 25.8 → 24.7 ms | 10.4 → 10.5 ms |
| Django | 744.8 → 739.9 ms | 286.2 → 218.7 ms | 26.9 → 27.3 ms |

Rust and TypeScript resolve their own way, so ripgrep and zod don't move.
Django's edit turn with `53011c8` was 333.7 ms in one run and 286.2 ms in
the next: the medians of one run are comparable to each other, not to
another run's.

The raw runs are in `bench/results/`: `*-walk-datafox-mac-studio.json`,
`*-init-mac-studio.json` and `*-replay-mac-studio.json`.

A note on the laptop: right after a tree of 3,000 files is copied, or a
binary built, every process start on it took about 260 ms for a while,
`/usr/bin/true` included. Wall times taken on it then measure that.

## What's next

An edit turn's stages at `6767e46`, median of 7, on mac_studio:

| Project | Check | Biggest stages |
| --- | --- | --- |
| Alamofire | 27.4 ms | `swift.load` 13.7, `swift.files` 5.4, `swift.resolve` 3.0 |
| Polly | 35.8 ms | `csharp.files` 7.9, `csharp.resolve` 7.6, `evaluate` 5.0, `derive` 4.9 |
| ripgrep | 74.6 ms | `rust.load` 33.6, `rust.resolve` 13.6, `rust.references` 4.9 |
| zod | 110.9 ms | `ts.sync` 80.9, `library` 16.7, `evaluate` 11.0 |
| fzf | 93.9 ms | `go.load` 76.6, `go.files` 10.3 |
| Gson | 25.9 ms | `java.load` 6.6, `java.files` 5.9, `java.resolve` 4.6 |
| httpx | 11.3 ms | `python.files` 5.0, `python.load` 2.4 |
| Django | 185.3 ms | `python.resolve` 50.4, `evaluate` 30.3, `library` 23.1, `derive` 22.2 |

What's left, in the order it pays:

- **Summarizing the edited file** is now the biggest stage of a turn on
  most projects: fzf's 257 KB `terminal.go`, ripgrep's `defs.rs`,
  Alamofire's `Session.swift`. RFD0019's plan stands: reparse a
  recently edited file incrementally, match `imports.scm` only where
  imports can be, and fold the walks into one. Beyond that, a file's
  summary would have to be kept per declaration, so an edit summarizes
  only the declarations it touched.
- **Project rules over every fact.** On Django, `library`, `evaluate`,
  `derive` and `store` are 86 ms of 185, and they read every fact each
  turn. A rule whose relations are what they were could keep its answers;
  that needs each relation's digest, kept up to date per file, without
  reading every row.
- **Placing every symbol.** Replaying left `python.resolve` at 50 ms on
  Django: placing 67,000 symbols and building the index, every check.
- **TypeScript's sync**, 81 ms of zod's turn: extracting the edited file
  is about half of it, and replacing its facts in SQLite most of the
  rest. zod's structure rules stream from the database (28 ms), which
  holds most of their facts.

## Invariants

- A check reads the project only through `Inputs`, and a report is reused
  only when `Inputs::changed` finds nothing changed (RFD0002). A listing
  reused from the last check is recorded as an input like one listed now.
- A listing is reused only when its directory's `stat` is what it was,
  and older than the racy window, as a file's contents are.
- What the server leaves from one check for the next is used only under a
  key its reader checks; it never reaches the disk.
- A replayed file has the references resolving it would add, and a check
  that replays has every fact a check resolving everything has.
- The store evaluates in memory or streams; the answers are the same
  either way.

## Alternatives

- **Let the watcher say what changed.** The server's watcher knows which
  paths changed, so a check could look only there. An event can be late,
  coalesced or lost (and a watcher can fail to start), so a check would
  sometimes miss an edit. A `stat` per directory costs a few milliseconds
  on Django and is never wrong in that way.
- **Keep the graph between checks and patch it.** That would make placing
  the symbols incremental too, but every stage after it would have to take
  a patch. Placing Django's symbols is most of the 50 ms its resolve
  takes now.
- **Keep resolutions on disk**, as Rust's are, so a check in its own
  process replays too. On Django, reading and writing them would cost
  about what resolving does.
- **Always read the database into memory.** On zod, whose database holds
  150,000 rows and whose rules read a few of them as they go, that costs
  more than it saves. **Always stream**: the slowest path for every mixed
  project.
