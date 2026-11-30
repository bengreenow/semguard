# RFD0022 - A turn parses and writes only what changed

- Feature Name: `a_turn_parses_and_writes_what_changed`
- Status: Accepted (by `leostera`, 2026-11-30, "go!")
- Author: `leostera`
- Start Date: `2026-11-30`
- Updated: `2026-11-30`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

After RFD0021, an edit turn still parsed the edited file from nothing and
wrote all of a TypeScript file's facts again. A turn that changed nothing
still had its report parsed, and printed again, by the client. Each of
those cost more than what the turn changed.

Now:

1. A server keeps the tree-sitter tree of each file it summarized after
   an edit. A file edited again is parsed from its last tree, and only
   what the edit touched is parsed again.
2. Replacing a source's facts writes only the rows that differ.
3. A Go or Java file's tags and imports are found in one walk of its
   tree.
4. A server serves a report in the form its client prints, so `--format
   json` copies the server's bytes without parsing them.
5. A server keeps the project a check opened while what opening it read
   holds.
6. FSEvents is loaded once a server watches, not in every process.

On mac_studio, with the same violations everywhere, fzf's edit turn goes
from 97.2 ms to 56.6, zod's from 136.9 ms to 99.3 and Alamofire's from
34.5 ms to 25.7. A turn that changed nothing takes 16–37% less on every
project: zod's from 21.2 ms to 13.4.

mimalloc isn't used: on mac_studio it made an edit turn 4–17% faster,
but its servers held 10–129% more resident memory, and Django's peaked
51% higher.

## Motivation

RFD0021 ended with what was left of an edit turn, in the order it pays:

| Project | Check | Biggest stages |
| --- | --- | --- |
| fzf | 88.9 ms | `go.load` 73.5, `go.files` 9.6 |
| zod | 111.6 ms | `ts.sync` 82.4, `library` 16.7, `evaluate` 11.3 |
| ripgrep | 71.1 ms | `rust.load` 32.8, `rust.resolve` 11.9 |
| Alamofire | 24.0 ms | `swift.load` 12.8, `swift.files` 4.6 |

`go.load` and `swift.load` are summarizing the edited file: fzf's
`src/terminal.go` is 8,966 lines, and once its tree is walked once
(below), parsing it is 42% of summarizing it. The spike of RFD0019
reparsed a file incrementally in 0.25 ms against 39 ms from nothing.
`ts.sync` extracts the edited file and replaces its facts in SQLite: on
the laptop, 83.5–91.5 ms of zod's turn. Replacing deleted every row of
the file and inserted it again, in every index of its relation, though
an edit changes a few.

A turn is also what happens outside the server. On the laptop, a reused
zod turn took 17.2 ms with `--format json` and 17.2 ms with `--format
human`, while the server answered in 0.8 ms. The client parsed the
server's 2.1 MB report into a `Report` (6.0 ms) only to print it again.
A process start took 4.7 ms against 2.2 ms for an empty Rust program,
about 1.3 ms of it loading CoreFoundation for FSEvents, which only the
server uses.

## How it's measured

As in RFD0021: `bench/turns.py` compares two builds, each with its own
copy of each project and its own server, checks that both find the same
violations, and takes the median of 9 alternating runs of the client's
wall time. The points are a check from nothing (`cold`), a turn that
appends a comment (`edit`), one that adds a function (`declare`) and one
that changed nothing (`reused`). An edit appends to the same file every
time, so from the second edit on, a server reparses it from its last
tree.

`bench/memory.py` reads a server's physical footprint at its peak after
the same turns, five rounds per build, in turns. `bench/stages.py`, new
here, gives an edit turn's stages: the median of each stage of the
report's `stages_ms` over 7 turns, through a warm server. Timings are from
mac_studio unless they say they're from the laptop, whose load averages
this afternoon were between 5 and 49.

## The changes

### Parsing an edited file from its last tree

A frontend now says what it keeps of a file it summarized
(`Frontend::Parsed`) and summarizes a file again from it
(`Frontend::summarize_again`). The tree-sitter frontends (Go, Java, Swift
and C#) keep the file's text and its tree. Python, Rust and TypeScript
keep nothing: their parsers (ruff's, syn and oxc) parse a file from
nothing.

To parse again, the old tree is edited with the one span where the texts
differ, from the first byte that differs to the last, widened to whole
characters. tree-sitter then parses again only the nodes that span
touches. tree-sitter recovers from a syntax error as what it reuses lets
it, so a tree with an error is never kept, and a tree parsed again with
an error is parsed again from nothing. The turn that breaks a file parses
it twice; a file that stays broken costs what it did before, one parse
per turn.

A server keeps what's parsed in memory, per project and language, for
at most 16 files and 1 MiB of their text: a Go file's tree takes about 32
times its text. It keeps a file's tree only if the check before had
summarized the file too, so the file was edited since. A first check
summarizes every file and keeps none. A file larger than the bound isn't
kept. A check in its own process (the CLI) keeps nothing.

**Tested against parsing from nothing.** The invariant is that a file
summarized again has the summary it has from nothing:

- `crates/anvil-lang-{go,java,swift,csharp}/tests/reparse.rs` edit every
  file of the pack's fixture ten times, for 30 seeds. Each edit deletes a
  span, copies one elsewhere, repeats or deletes a line, adds a blank one,
  or changes a character. After every edit, the summary made from the
  kept tree is compared with the one made from nothing.
- The examples `reparse_oracle_{go,java,swift,csharp}` do the same over
  a project's files. Over every file of fzf, Gson, Alamofire and Polly,
  ten seeds of ten edits each found no difference.
- Before the fallback for trees with an error, the tests found Java's
  `Legacy.java` and C#'s `Orders.cs` summarized differently.
- Unit tests pin the span: in bytes, widened to whole characters when two
  characters share their first or last byte, with rows and columns. They
  also pin that a tree with an error isn't kept, and the bounds. Nine
  mutations of the span, the fallback and the bounds each fail a test.
- Through the server, scripted edits of fzf, Gson, Alamofire and Polly
  were each checked as a check without the server checks them, with the
  same violations and bindings. The edits appended code, added code
  before the last line, broke the syntax and fixed it, and replaced code in
  place.

Summarizing `terminal.go` after a line inserted in its middle went from
84 ms to 45 on the laptop. What's left is extraction: running `tags.scm`
and `sites.scm` over the tree, and walking it.

### Writing only the rows that changed

`Writer::replace` read nothing before: it deleted every row of the source
in every relation and inserted the new ones. It now reads the source's
rows of each relation as the integers they hold, with their row ids, and
writes what differs: rows that are gone are deleted by id, and new rows
are inserted in the order they are now. A relation none of whose rows
changed isn't touched, so `finish` doesn't `ANALYZE` it again either. A
new source is written as before, without reading.

A test replaces sources' facts eight times over, with facts that share
some with those they replace, for 60 seeds. After each replace, the database
holds what a database written once with the latest facts holds. Five
mutations of the diff each fail it or the unit tests. Through
the server, scripted edits of zod's `schemas.ts` each gave a check
without the server's report. The edits added functions, renamed a
declaration and back, deleted a line, and broke the syntax and fixed it.

On the laptop, zod's `ts.sync` went from 83.5–91.5 ms to 55.5–55.7.

### One walk of a Go or Java file's tree

`tags.scm` and `imports.scm` were two queries, each a walk of the tree.
Their captures are named apart, so they compile as one `Query` now, and
each file is walked once. `anvil facts` prints the same facts, in the
same order, for fzf (48,585 lines) and Gson (118,590). A query that
doesn't compile fails with its file and line. Summarizing `terminal.go`
went from 76.5–79.8 ms to 64.1–65.5 on the laptop.

### The report in the form its client prints

A server kept a report and served it as a `Report`. The client parsed it
and printed it again, as JSON for `--format json`, the form agents and
`pi-anvil` read. A check now says the form it wants (`Form::Report` or
`Form::Json`), and the server makes each form once per report it keeps.
For `Form::Json` it sends the report's JSON body raw, and the client
copies it and appends how it was served in one write. Its watcher
prepares the form its last client wanted.

The JSON renderer moved from the CLI into `anvil_check::json`, typed, so
the server and the client share it, with no `serde_json::Value` outside
the edges `json-edges.dl` allows. A golden test pins its bytes, and a
report served as JSON is the report a check without the server prints,
key order included. A check the watcher starts is tested to prepare the
form the last client wanted (`1d365e1`).

On the laptop, a reused zod turn with `--format json` went from 17.7–18.2
ms to 9.7, Django's from 18.1–18.5 ms to 14.2. `--format human` still
parses the `Report`.

### The project a check opened

Opening a project reads its configuration and rules. A server now keeps
what it opened, and a check opens it again only if what opening it read
changed (`Opened::holds`). A kept report is reused only if the opened
project still holds, so a rule edited in place is seen. On the laptop,
this took 0.4–1.4 ms off a server's answer on httpx, Gson, Alamofire and
Polly.

### FSEvents, once a server watches

Every `anvil` process loaded CoreServices at start, for FSEvents, though
only the server watches. `crates/anvil-fsevents` now opens it with
`dlopen` when a server starts watching, and runs its stream on a
dispatch queue. It's the one crate that allows `unsafe` (accepted by
`leostera`, 2026-11-30). A lost event means "check again". Elsewhere the
server watches with `notify`. On the laptop, `anvil --version` went from
4.7 ms to 3.3.

### A stage timed twice

`cache.save` runs once per language, and a report's `stages_ms`, keyed
by name, kept only the last. `Stages::push` now adds a repeated stage's
time to its first entry.

## Results

`0847a38 → 1a7adfe`, every change:

| Project | Cold | Edit turn | Declare turn | Reused turn |
| --- | --- | --- | --- | --- |
| Alamofire | 99.3 → 93.6 ms | 34.5 → 25.7 ms | 34.2 → 25.8 ms | 8.4 → 6.6 ms |
| Polly | 222.1 → 222.7 ms | 42.0 → 37.5 ms | 42.5 → 37.6 ms | 12.3 → 9.3 ms |
| ripgrep | 143.7 → 145.7 ms | 73.2 → 69.8 ms | 73.5 → 71.8 ms | 9.3 → 6.9 ms |
| zod | 152.9 → 149.8 ms | 136.9 → 99.3 ms | 138.4 → 104.3 ms | 21.2 → 13.4 ms |
| fzf | 124.9 → 105.0 ms | 97.2 → 56.6 ms | 98.5 → 57.5 ms | 8.1 → 6.3 ms |
| Gson | 132.0 → 123.4 ms | 31.5 → 26.2 ms | 31.1 → 27.1 ms | 8.6 → 6.8 ms |
| httpx | 39.4 → 37.7 ms | 21.7 → 20.6 ms | 21.0 → 19.6 ms | 10.4 → 8.7 ms |
| Django | 693.4 → 689.5 ms | 157.7 → 147.2 ms | 155.7 → 149.4 ms | 26.1 → 21.7 ms |

Each change on its own, against the commit before it:

| Change | Project | Cold | Edit turn | Declare turn |
| --- | --- | --- | --- | --- |
| one walk (`d5c28e9`) | fzf | 122.8 → 105.8 ms | 94.4 → 83.7 ms | 97.0 → 85.1 ms |
| | Gson | 126.4 → 120.3 ms | 28.6 → 28.4 ms | 29.1 → 28.7 ms |
| reparse (`3a54483`) | fzf | 106.8 → 105.2 ms | 85.4 → 57.3 ms | 86.6 → 58.7 ms |
| | Alamofire | 88.2 → 92.3 ms | 31.5 → 25.5 ms | 31.5 → 25.7 ms |
| | Gson | 120.5 → 120.2 ms | 28.3 → 26.7 ms | 27.9 → 26.6 ms |
| | Polly | 212.4 → 214.0 ms | 38.3 → 38.9 ms | 39.5 → 39.3 ms |
| rows that changed (`1a7adfe`) | zod | 146.0 → 150.5 ms | 126.2 → 99.1 ms | 127.8 → 102.9 ms |
| | Django | 693.9 → 694.1 ms | 150.7 → 150.9 ms | 150.8 → 151.2 ms |

The changes up to `a923f6e` (the project kept, FSEvents and the report in
its client's form) took every project's reused turn down by 1.8–8.1 ms,
zod's the most, from 22.0 ms to 13.9: its report is the largest, 2.1 MB.
In the same run, edit turns gained 1.4–8.3 ms on every project but
Django, whose edit turn moved by 0.5 ms.

The reparse saves what parsing the edited file cost: fzf's `terminal.go`
is 8,966 lines, Alamofire's `Session.swift` 1,441, Gson's `Gson.java`
1,288 and Polly's `ResiliencePipelineBuilderBase.cs` 149. ripgrep's,
httpx's and Django's edited files are Rust and Python, whose parsers keep
nothing. Only TypeScript's facts are written to SQLite, so writing only
the rows that changed leaves Django's turn, which edits a Python file, as
it was.

The slice also has three changes to what Rust's extraction reads
(`604bdc5`, `5c11a56` and `d7b0cae`): SAFETY comments where clippy reads
them, and the items a macro call is written with. ripgrep, the one Rust
project here, has the violations it had.

**Memory.** Kept trees cost little: fzf's server peaked at medians of
59.8 MiB before the reparse and 60.1 after (`bench/memory.py`, five
rounds). On Django, `0847a38`'s server peaked at 348–477 MiB (median 395)
and `a923f6e`'s at 454–506 (median 468). In a second run, with
`MIMALLOC_PURGE_DELAY=0` set, which the system allocator ignores,
`a923f6e`'s peaked at 362–473 (median 454). One build's runs differ by
as much as the two builds do.

The raw runs are in `bench/results/`, from `2026-11-30T12-59-47Z` on:
`*-rfd0022-slice-mac-studio.json` (the slice), `*-rfd0022-mac-studio.json`
(`0847a38 → a923f6e`), `*-one-walk-mac-studio.json`,
`*-reparse-mac-studio.json`, `*-store-diff-mac-studio.json`,
`*-mimalloc-mac-studio.json`, `*-mimalloc2-mac-studio.json` and
`*-mimalloc-purge0-mac-studio.json`, each one's memory in
`*-memory-*-mac-studio.json`, and the stages below in
`*-stages-rfd0022-mac-studio.json`.

## What's next

An edit turn's stages at `1a7adfe`, median of 7 (`bench/stages.py`),
against RFD0021's at `af0c3a4`:

| Project | Check | Biggest stages |
| --- | --- | --- |
| Alamofire | 24.0 → 17.6 ms | `swift.load` 6.6, `swift.files` 4.8, `swift.resolve` 2.6 |
| Polly | 28.0 → 25.1 ms | `csharp.resolve` 6.5, `csharp.files` 4.8, `csharp.load` 4.3, `derive` 4.0 |
| ripgrep | 71.1 → 71.3 ms | `rust.load` 33.3, `rust.resolve` 11.7, `rust.references` 4.8, `rust.facts` 4.1 |
| zod | 111.6 → 80.1 ms | `ts.sync` 53.1, `library` 13.5, `evaluate` 12.2 |
| fzf | 88.9 → 48.3 ms | `go.load` 34.3, `go.files` 9.1, `go.resolve` 2.5 |
| Gson | 21.3 → 18.7 ms | `java.files` 5.3, `java.resolve` 4.3, `java.load` 3.6, `derive` 2.1 |
| httpx | 10.3 → 10.2 ms | `python.files` 4.8, `python.load` 2.1, `python.resolve` 1.7 |
| Django | 139.2 → 118.6 ms | `python.resolve` 38.9, `derive` 17.4, `python.load` 14.4, `library` 11.7, `store` 11.1 |

fzf's `go.load` shows the reparse: 61.1 ms for the first edit, which
parses `terminal.go` from nothing, then 33.5–35.2 for each after it.

A correction: ripgrep's check, in both tables here and in RFD0021's,
counts `rust.symbols`, `rust.references` and `rust.facts` twice. They're
phases of `rust.resolve`, and a check's total added both. Without them,
its check at `1a7adfe` took 59.8 ms, not 71.3. Since the fix, a Rust
check's `rust.resolve` is what resolving took besides its phases.

What's left, in the order it pays:

- **The project's facts, every turn.** On Django, `derive`, `store`,
  `library` and `evaluate` are 48.7 ms of 118.6, each over every fact of
  the relations the rules read, whichever changed. Making them take a
  patch is the largest change left.
- **Placing every declaration**: most of Django's 38.9 ms
  `python.resolve` is placing 67,000 symbols and indexing them again.
  RFD0021's alternative still stands: keeping the graph between checks,
  which the stages after it would have to take as a patch too.
- **TypeScript's extraction**, most of zod's 53.1 ms `ts.sync`. On the
  laptop, extracting `schemas.ts` with its syntax facts takes 33–36 ms,
  and 5.7 without them. It makes 62,315 facts, each a `Vec` of values,
  and the ids of a file's nodes all start with its path, so sorting them
  to drop duplicates compares that path over and over.
- **What a tree-sitter file's summary does after parsing.** fzf's
  `go.load` is now running `tags.scm` and `sites.scm` over the whole tree
  and recording what they match, though an edit changes a few nodes.
  ripgrep's 33.3 ms `rust.load` is syn, which parses `defs.rs` from
  nothing.
- **One walk per language.** Django is walked for Python, then again for
  TypeScript (`ts.sync`, 6.8 ms). The second walk finds most listings
  made by the first, but matches each of Django's 7,051 files against
  the `.gitignore`s and excludes again, to keep its 111 JavaScript files.
- **The cache's locks.** In a profile of Django's server over 40 edit
  turns, a check's threads waited on the lock of the cache's memory to
  remember each file and to read it back, and on the listings' shards.
- **`--format human` and `--format github`** still parse the report in
  the client.

## Invariants

- A file summarized again from what was kept of it has the summary it has
  from nothing. The tests check this over random edits of each
  tree-sitter language's fixture, and the examples over real projects.
- A kept tree has no error, and a tree parsed again with an error is
  parsed again from nothing.
- What's kept of files is bounded, by files and by the bytes of their
  text, and a first check keeps nothing.
- After a replace, a source's rows are the rows of its facts, however
  many times they were replaced before.
- A report served in a form is what a check without the server prints
  in it.
- Only `crates/anvil-fsevents` allows `unsafe`.

## Alternatives

- **mimalloc.** On mac_studio, against the system allocator, with the
  same violations (`f06b6d0` on `spike/allocator`, against `a923f6e`):

  | Project | Cold | Edit turn | Reused turn | Server RSS |
  | --- | --- | --- | --- | --- |
  | Alamofire | 92.9 → 77.7 ms | 32.0 → 30.0 ms | 6.6 → 6.7 ms | 97 → 158 MiB |
  | ripgrep | 147.5 → 100.5 ms | 71.2 → 59.0 ms | 7.2 → 7.4 ms | 154 → 323 MiB |
  | zod | 143.6 → 107.7 ms | 130.6 → 121.8 ms | 13.3 → 13.7 ms | 201 → 320 MiB |
  | Django | 696.4 → 662.3 ms | 153.4 → 147.3 ms | 22.7 → 22.4 ms | 656 → 723 MiB |

  Django's server peaked at a median of 705 MiB with mimalloc, against
  468 without. With `MIMALLOC_PURGE_DELAY=0`, it peaked at 648 against
  454, and Polly's and Django's edit turns got 11–13% slower than without
  mimalloc. A turn that changed nothing is the turn an agent takes most,
  and mimalloc doesn't make it faster. A server stays up for every
  project an agent works in, and with mimalloc each held 10–129% more.
  The cold turns it speeds up are a server's first. So it's out, and the
  allocations that make the system allocator slow are what to cut.
  `spike/allocator` keeps the one-line change. A first run, on
  `652d30b`, found the same: Django's server peaked at a median of 481
  MiB without mimalloc and 711 with it.
- **Reparse without the fallback.** A tree parsed again with an error can
  differ from the tree parsed from nothing, as it did in Java's and C#'s
  fixtures. Parsing such a file twice only costs its turn the
  parse it always paid.
- **Keep every file's tree.** A tree takes about 32 times its text, and
  an agent edits a few files at a time.
- **Keep a source's last facts in memory to diff against.** It would
  skip reading its rows back, but the database is the truth, and another
  process may have written it since.
- **Write the store through a temporary table and `EXCEPT`.** Every row
  would still be inserted once.
