# RFD0021 - A turn resolves only what it can change

- Feature Name: `a_turn_resolves_what_it_can_change`
- Status: Accepted (by `leostera`, 2026-11-30, "go!")
- Author: `leostera`
- Start Date: `2026-11-30`
- Updated: `2026-11-30`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

RFD0020 replays what the last check resolved of every file whose key
holds. A file's key held every file's interface, so a turn that declared
anything (a new function, a removed one, a new import) resolved every file
again. That is the turn an agent takes whenever it writes new code, and on
Django it cost 292 ms, against 225 ms for a turn that appends a comment.

Now a file is resolved again only if its own content changed, or if it may
look up a name whose lookups may find something else now. A check finds
those names from what changed in the files whose declarations or imports
changed, and finds which files may look each up from what each file
writes. Hashes of names only route that search: whether something changed
is decided on whole summaries.

Five smaller changes, each measured on its own, cut what else a turn did
for every file:

1. Placing a project's declarations makes each id once, and makes every
   file's ids at once.
2. A walk's threads don't wait on each other's locks.
3. datafox folds an aggregate as it finds its solutions (`693e410`).
4. A server answers before its cache's disk is written.
5. A check derives no relation no rule reads.

On mac_studio, with the same violations everywhere, the finer keys and
the first four changes take Django's turn that adds a function from 292
ms to 172, and its edit turn from 225 ms to 173. Gson's turn that adds a
function goes from 50.9 ms to 32.7, Polly's from 61.8 ms to 45.1 and
Alamofire's from 41.7 ms to 36.2. The fifth takes 5–7 ms more off
Django's.

## Motivation

RFD0020 said finer keys "would need to know which files each name was
looked up in", and turned that down as RFD0007 had for Rust: a dependency
missed while resolving gives a wrong answer rather than a slow one. So
every key held every file's interface, and any declaration anywhere
changed every key.

`bench/turns.py` timed only a turn that appends a comment, which declares
nothing and so replayed every file but one. It now also times a turn that
adds a function to the edited file, as an agent's turn adds one, and as
`bench/defects.ts` plants its defects (the `declare` point). On Django,
with `6767e46` (RFD0020's code):

| Stage | Time | What it did |
| --- | --- | --- |
| `python.resolve` | 125 ms | placing every declaration, then resolving every file again |
| `evaluate` | 31 ms | `structure/large-types`, counting 40,000 members of 5,000 types |
| `python.load` | 20 ms | walking the tree, its threads waiting on two locks |
| `python.files` | 16 ms | checking the edited file, then writing the cache |

Of the turn's 260 ms of stages, 192 were in these four.

## How it's measured

`bench/turns.py` (RFD0019) compares two builds, each with its own copy of
each project and its own server, and checks that both find the same
violations. Each point is the median of 9 alternating runs, the wall time
of the client process. The points are: a check from nothing (`cold`), a
turn that appends a comment (`edit`), a turn that adds a function
(`declare`) and a turn that changed nothing (`reused`).

Stages come from the report's `stages_ms`: `stages.py` for an edit turn,
and `plant.py` for a turn that adds a function, each the median of 7
turns. Timings are from mac_studio unless they say they're from the
laptop.

## The changes

### What a file may look up

Resolving a file reads the file's summary and an index of what every file
of its language declares, and it queries the index only by names. So
every name resolving a file may look up can be read off its summary:

- what its declarations are named, split on `.`, and the segments of the
  namespaces they're in;
- the paths and aliases of its imports;
- the segments of its references, and the names of the methods it calls;
- in Python, where a file is a module, its directories and its module's
  name.

A file keeps this set as `Shape::looks_up`, hashed and sorted, with its
summary. It's computed for a file whose content the last check didn't
see, and kept for every other.

### What changed

For each file whose interface changed, appeared or went, a check compares
its old and new summaries and finds what another file's lookups may find
differently in it:

- **each name whose declarations, in order, aren't what they were**. A
  lookup finds the first declaration of a name, so the order counts.
  Declarations are compared whole, by kind, name, namespace and parent; a
  dotted name adds its parts.
- **in Python, each name its imports bind that isn't bound as it was**,
  and whether its `*` imports changed. A Python module's imports are its
  members, so `from a import x` makes `x` a name of the module. A lookup
  goes on through what other modules import: if `b` imports `x` from `a`
  and `x` changed in `a`, then `x` in `b` may find something else too.
  So each change goes through every module's imports until nothing more
  changes (`through_imports`). Each round reads every import once,
  indexed by what each import reads.

A file is then resolved again if its own key changed (its content, name,
unit, and the language's units), or if it may look up a changed name.
Every other file is replayed.

In any language but Python, a file's imports are seen by that file alone,
so changing one resolves only that file. A C# namespace that appears or
goes changes no lookup by itself: a lookup that goes into a namespace and
finds no type there goes on as if it hadn't, so only a type in it changes
what it finds, and that type's name changed. With namespaces left
untracked, 1,500 random projects under random edits never failed, so the
tracking was removed.

**Hashes route; they never decide.** Two names with the same hash only
make a file be resolved again. Whether a declaration or an import is what
it was is decided on the whole summaries, which `Shape` keeps (they're
the summaries the cache already holds in memory, shared).

### Where a reference's ends are

An entry used to name a reference's ends by their offset among every
symbol placed, so a declaration added to one file moved the ends of every
later file's. Ends are now named by their file and their place in it (0
for the file, 1 plus its index for a declaration), so what one file adds
moves no other file's. A file whose declarations changed has its old
places matched to the new ones by what each declaration is, and the
how-manyth of those it is, and its entry is kept with its ends moved.

### Tested against resolving everything

The invariant is RFD0020's: a check that replays has every fact a check
that resolves everything has. A name missing from what a file may look
up would break it, and give a wrong answer rather than a slow one. So:

- `crates/anvil-lang-{python,csharp,swift}/tests/replay.rs` make 150
  random projects each and edit each 10 times: declarations and methods
  inserted, removed, renamed and swapped; imports, usings and bodies
  changed; namespaces moved; files added, deleted and rewritten. After
  every edit, a replaying check is compared with one that resolves
  everything, fact for fact.
- Python's also follows five chains through other modules' imports: an
  import of what another module imports, of what a `*` import brings, and
  from the package a module is in; a module another module imports,
  appearing; and a `*` import changed.
- Seventeen mutations of the planner, each breaking one of its parts on
  purpose (lookups, moves, order, parents, what imports bind, `*` imports,
  the closure through imports, relative imports, a module appearing),
  each failed at least one of these tests.
- On Django, httpx, Polly, Alamofire, Gson and fzf, 27 scripted edits were
  each checked through the server and from nothing, with the same
  violations and bindings.

On the laptop, Django's `python.resolve` for a turn that adds a function
went from 129 ms to 51, and for one that adds an import from 127 ms to 48.
A body edit takes what it took, 50 ms. Removing `from
django.db.models.aggregates import *` from `django/db/models/__init__.py`
reaches 1,834 names through the imports, and costs what resolving
everything does.

### Placing every declaration

Placing Django's 67,275 symbols made each id twice, a `String`
joined with `format!` and then the `Arc<str>` the graph keeps, and looked
each up twice in the graph. `ids::decls` now joins an id by hand into the
`Arc<str>` the graph keeps, `Graph::add` looks it up once, and every
file's ids and names are made in parallel before the files are placed in
order, as before, so an id two files would take is made unique the same
way. On the laptop, making each id once took an edit turn's
`python.resolve` from 53.2 ms to 47.7, and making them in parallel took a
turn that adds a function from 50.0 ms to 38.6.

### The walk's locks

RFD0020's walk kept every directory's listing behind one lock, and every
file it found behind another. On Django, 1,659 of the walk's 2,917
samples were waiting on them. Listings are now kept in 64 shards, by
path, and each directory returns the files it found to its parent, so the
walk's threads share no lock.

### Aggregates as they're found

`structure/large-types` counts each type's members: `members(T, count(M))
:- parent(M, T), structure_type(T).` On Django that was 30.1 ms of
`evaluate`'s 30.3. datafox's compiled backend handed each solution to its
interpreter's aggregation, which kept every solution in a hash set, then
grouped them in a tree. It now folds each group as solutions are found,
grouped by hash and borrowing values from the store. Only `sum` needs
distinct solutions: a count counts distinct values, and a repeated value
changes no minimum or maximum. Groups come out in key order, as before.

### A server's cache writes, after the answer

A server's check kept each result in memory and wrote it to disk before
it answered: on Django, the syntax rules' answers are 5.6 MB, checksummed
and written through a temporary file. The server reads what it keeps from
its memory, so its writes now go to one thread that does them in order,
after the answer. On the laptop, this took Django's `python.files` from
15.0 ms to 8.4, and `cache.save` from 1.0 ms to 0.2. The CLI, which keeps
nothing in memory, still writes before it ends. A server flushes its
writes before it exits, and another process reads what was written
before, as it would if the server had been killed mid-write: every reader
takes what it can't use as a miss.

### Relations no rule reads

Every check derived `within`, a row per symbol and ancestor, and
`module_of`, a row per symbol in a module, though only Rust's rules read
`within` and no rule in a pack reads `module_of`. On Django they were
256,531 and 63,415 of the 544,256 rows a check derived. They're now
derived only when they're read, as the reference relations are since
`a139c8b`: for the rules that read them, for `anvil query` when its query
does, and always for `anvil facts`.

## Results

`6767e46 → af0c3a4`, every change but the last:

| Project | Cold | Edit turn | Declare turn | Reused turn |
| --- | --- | --- | --- | --- |
| Alamofire | 98.2 → 94.8 ms | 39.4 → 36.0 ms | 41.7 → 36.2 ms | 8.9 → 8.8 ms |
| Polly | 229.0 → 221.6 ms | 53.0 → 45.5 ms | 61.8 → 45.1 ms | 12.9 → 12.7 ms |
| ripgrep | 148.2 → 146.8 ms | 77.1 → 73.7 ms | 80.2 → 75.2 ms | 9.7 → 9.7 ms |
| zod | 150.5 → 151.6 ms | 140.9 → 141.6 ms | 141.6 → 143.0 ms | 22.8 → 22.2 ms |
| fzf | 125.2 → 123.9 ms | 104.4 → 99.8 ms | 104.9 → 101.8 ms | 8.5 → 8.5 ms |
| Gson | 129.9 → 131.3 ms | 36.9 → 33.0 ms | 50.9 → 32.7 ms | 8.6 → 8.5 ms |
| httpx | 39.2 → 39.2 ms | 24.3 → 23.4 ms | 24.9 → 22.6 ms | 8.9 → 10.1 ms |
| Django | 727.8 → 692.6 ms | 225.1 → 172.6 ms | 291.9 → 172.4 ms | 27.3 → 26.7 ms |

Rust and TypeScript resolve their own way, so ripgrep and zod move
little. httpx's reused turns spread from 8.0 ms to 15.8 with either
build, so its 1.2 ms is noise. A few of the base's edit turns were
answered `reused`: the server's watcher had started their check before
the client asked, and the client waited for it.

Django's turn that adds a function, by stage, two runs of each build:

| Stage | `6767e46` | `af0c3a4` |
| --- | --- | --- |
| `python.resolve` | 125.0, 124.3 ms | 40.4, 41.8 ms |
| `evaluate` | 31.0, 30.3 ms | 9.1, 8.9 ms |
| `library` | 23.5, 21.9 ms | 22.4, 24.1 ms |
| `derive` | 23.0, 22.9 ms | 22.0, 23.5 ms |
| `python.load` | 19.8, 20.3 ms | 14.9, 15.3 ms |
| `python.files` | 15.8, 15.6 ms | 9.2, 9.5 ms |
| `ts.sync` | 10.2, 10.1 ms | 6.5, 6.5 ms |
| `store` | 9.5, 10.0 ms | 10.2, 11.6 ms |
| `cache.save` | 1.0, 1.0 ms | 0.2, 0.2 ms |
| all of them | 260.1, 259.9 ms | 137.3, 146.7 ms |

The last change, `af0c3a4 → c378c08`, on the same turn: `derive` 24.0
and 23.6 ms → 17.4 and 18.7, and all the stages 142.7 and 142.8 ms →
134.5 and 136.0. Since then, `structure_at` holds where modules are
alone, as its rules ask (`e1361bf`): on the laptop, Django's `library`
went from 23.8 and 23.3 ms to 12.6 and 13.1.

**Memory.** `turns.py` reads each server's resident memory once, after
its turns: on Django, 598 MiB with `6767e46` and 664 with `af0c3a4`. One
reading tells little. `bench/memory.py` asked each build's server for
the same turns five times, in turns, and read its physical footprint at
its peak:

| Build | Peak footprint, each run |
| --- | --- |
| `6767e46` | 419.0, 369.8, 368.1, 375.5, 454.8 MiB |
| `af0c3a4` | 472.7, 517.5, 490.5, 507.1, 492.9 MiB |
| `c378c08` | 355.1, 363.8, 480.3, 416.8, 362.6 MiB |

In this run, each of `af0c3a4`'s peaks was higher than the others'
medians. Five runs of each build just before, by the same steps before
they were `bench/memory.py`, peaked at medians of 371.6, 387.9 and 382.7
MiB, with `af0c3a4`'s highest at 527.1. One build's runs differ by more
than these changes do; why they differ is in What's next.

The raw runs are in `bench/results/`: `*-rfd0021-mac-studio.json` and
`*-memory-rfd0021-mac-studio.json`.

## What's next

An edit turn's stages at `af0c3a4`, median of 7:

| Project | Check | Biggest stages |
| --- | --- | --- |
| Alamofire | 24.0 ms | `swift.load` 12.8, `swift.files` 4.6, `swift.resolve` 2.5 |
| Polly | 28.0 ms | `csharp.resolve` 7.0, `csharp.load` 5.1, `csharp.files` 4.9, `derive` 4.8 |
| ripgrep | 71.1 ms | `rust.load` 32.8, `rust.resolve` 11.9, `rust.references` 4.9, `rust.facts` 4.2 |
| zod | 111.6 ms | `ts.sync` 82.4, `library` 16.7, `evaluate` 11.3 |
| fzf | 88.9 ms | `go.load` 73.5, `go.files` 9.6 |
| Gson | 21.3 ms | `java.load` 5.6, `java.resolve` 4.8, `java.files` 4.8 |
| httpx | 10.3 ms | `python.files` 4.8, `python.load` 2.1, `python.resolve` 1.6 |
| Django | 139.2 ms | `python.resolve` 41.2, `derive` 22.5, `library` 22.4, `python.load` 15.1 |

What's left, in the order it pays:

- **Summarizing the edited file** is most of a turn on fzf (`go.load`,
  for its 257 KB `terminal.go`), ripgrep and Alamofire. RFD0019's plan
  stands: reparse a recently edited file incrementally, and match
  `imports.scm` only where imports can be.
- **TypeScript's sync**, 82 ms of zod's turn, unchanged since RFD0020.
- **The project's facts, every turn.** On Django, `derive`, `library`,
  `store` and `evaluate` were 64 ms of 139, all over every fact.
  `c378c08` and `e1361bf` took about 6 and 10 ms of it off. What's left
  reads every fact of the relations the rules read, whichever changed.
- **Placing every declaration**: most of Django's 41 ms `python.resolve`
  is placing 67,000 symbols and indexing them, though a turn changes a
  few. Keeping the graph between checks would make this incremental too,
  and every stage after it would have to take a patch.
- **A `*` import changed** still reaches everything that may look a name
  up through it, which in Django's `django/db/models/__init__.py` is
  nearly everything.
- **A server's memory, over many turns.** On the laptop, over 72 turns on
  Django (9 edits, then 9 functions added, four times), a server's
  footprint either stayed near 300 MiB or grew with every 18 turns to
  600–830 MiB, and stayed there. It grew with builds from before these
  changes (`6d71a4a`, in 2 runs of 3) and after (`8ac17db`, in 3 of 4),
  and never in 3 runs of `dfaa1ab`'s. A check allocates on every core and
  frees on one; whether another allocator keeps a server's memory flat,
  and what it does to a turn's time, is the next thing to measure.

## Invariants

- A check that replays has every fact a check resolving everything has
  (RFD0020). Each file's replay is checked against resolving everything,
  in random projects under random edits, in every language whose names
  `anvil_lang::resolve` looks up.
- Resolving a file queries other files' declarations only by names its
  summary writes, and, in Python, by what the imports it goes through
  bind. A `Scopes` that looks a name up otherwise must add it to what the
  file may look up, or replaying gives a wrong answer.
- Hashes of names only choose which files to resolve again: what changed
  is decided on whole summaries.
- What a server keeps in memory is on disk once its writes are flushed,
  and it flushes them before it exits. Every reader of the cache takes
  what it can't use as a miss.
- A relation no running rule reads isn't derived; `anvil facts` derives
  every one.

## Alternatives

- **Record each lookup's dependencies as it's made**, as RFD0007 and
  RFD0020 considered. Every path the resolver takes would have to record
  what it read, and one that didn't would give a wrong answer. What a
  file may look up is read off its summary instead, at one place, and
  checked against resolving everything.
- **A digest per name of every scope**, kept up to date per file. It
  would find what changed without comparing summaries, but comparing the
  summaries of the files a turn changed costs less than a millisecond.
- **Write the cache before answering, in parallel.** The check would
  still wait for the slowest write.
- **Keep the graph between checks and patch it.** Still out, as in
  RFD0020: placing is now 41 ms of Django's 139, and every stage after it
  would have to take a patch.
