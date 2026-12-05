# RFD0002 - anvil server: checks kept warm between changes

- Feature Name: `anvil_server`
- Status: Accepted (by `leostera`, 2026-11-24, "i want `anvil server`")
- Author: `leostera`
- Start Date: `2026-11-24`
- Updated: `2026-11-24`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

`anvil server` is a daemon, one per anvil home, that `anvil check` finds or
starts, as `xvp` finds `xvpd`. It keeps each project's last report and
everything that report was computed from. A check of a project where
nothing changed is answered by looking at the project's files again, not
by checking it again. A project that changed is checked again, in the
background as soon as the change is seen, so a check asked for after an
agent's edits usually finds its answer ready.

## Motivation

pi-anvil runs `anvil check` twice per agent run: once when it starts, and
once when it's about to stop. A cached check of rust-analyzer (953 files,
882 thousand facts) takes 244 ms (bench/, `profiled`), almost all of it
resolving names and deriving facts that the last check already had. The
first check of a run usually follows a check of the same tree; the
second follows edits made seconds or minutes before. Neither should cost
a whole check.

## Goals

- A check of an unchanged project in about the time it takes to `stat` the
  files it depends on: under 20 ms for rust-analyzer.
- A check after a change that finds the answer already computed, when the
  change was made long enough before it was asked for.
- The same report with or without the server: the same violations, rules
  and exit code, and the same error when a check fails. Only timings
  differ, and the JSON report's `server` says how the server answered.
- Nothing to set up: `anvil check` starts the server, replaces one of
  another build, and works without it if it can't start.

## Non-goals

- Incremental resolution: re-resolving only what a change touches. A
  changed project is checked whole, as without the server.
- Keeping graphs in memory between changes. The server keeps reports and
  inputs, which are small; the content-addressed cache keeps the rest.
- Windows. The server uses Unix sockets; elsewhere `anvil check` runs in
  its own process.

## Guide-level explanation

Nothing changes for a user: `anvil check` prints and exits as before.
In a Git or semguard project the first check starts the server, and it
answers checks until idle for 30 minutes. Outside a project, a check
still uses the default packs but runs in the client. This keeps a
cancelled scan of a parent directory or filesystem root from continuing
in the shared worker pool after its client has gone. An explicit
`SEMGUARD_SERVER=on` opts a loose directory back into the daemon.

```sh
anvil check                 # starts the server if none runs
anvil check --no-server     # checks in this process
anvil server                # runs the server in the foreground
anvil server status         # what it runs, and the projects it keeps
anvil server stop
```

`ANVIL_SERVER=off` turns the server off, and so does `CI`: a CI job checks
once, and a daemon would outlive it.

## Reference-level explanation

### Architecture and boundaries

```text
crates/
├── anvil-cache    + Inputs: what a check read of the project, and whether it changed
├── anvil-check    reads the project only through Inputs; a Report crosses the socket
├── anvil-rust     reads the project only through Inputs
├── anvil-server   the protocol, the client that finds or starts the server, and the server
└── anvil          `check` asks the server; `server` runs, stops and describes it
```

### Data model and interfaces

**Inputs.** A check reads the project only through an `Inputs`, which
records each thing it looked at, by path:

- a file's bytes: its `stat` when read, and the digest of what was read;
- a path's kind: a file, a directory, or nothing (a module file looked
  for, a `src/main.rs` that isn't there);
- a directory's entries, by name (the rules directory, a workspace glob).

`Inputs::changed` looks again and returns the first that changed, or
none. A file whose `stat` is the same, and old enough that a change
within the same timestamp would show (the cache's racy window), is the
same file; one whose `stat` changed but whose size didn't is read and its
digest compared, so a file touched but not changed is the same file.

**Protocol.** JSON-RPC 2.0, one message per line, on
`~/.anvil/server.sock` (mode 0600), as `xvp`'s `jsonrpc.rs`:

| method | params | result |
|---|---|---|
| `about` | | `{ version, build, pid, up_ms }` |
| `check` | `{ root, stream? }` | the report, and how it was served |
| `status` | | the projects kept: root, inputs, last check |
| `stop` | | |

For a human check, the client requests `stream: true`. A fresh check may
send `check/diagnostics` notifications with `{ request, violations }`
before its final response. Files and project rules can finish in any
order. Suppressed findings never leave the checker; findings the baseline
might accept wait for the final sort and classification. A reused reply
already has the complete report and needs no notifications. The default
client prints each new error immediately. It groups new warnings from
the final report by file and rule, with one explanation and a row for
each occurrence in source order. Streamed errors are not printed again.
With `--format full`, both severities stream individually. A diagnostic
with a parser range carries both endpoints and a short source excerpt in
the notification and the completed report. A reused report does not
reread a file for display. JSON keeps the complete report and raw query
bindings.

`build` is the server binary's device, inode, length and modification
time, so a server started before `cargo install` is replaced by the next
check.

### Lifecycle and failure semantics

The server holds `~/.anvil/server.lock`, with its pid in it, for as long
as it runs; a second server exits when it finds the lock taken. A client
connects, asks `about`, and if the build isn't its own, asks the server to
stop, waits for the lock to be free, and starts its own, in a process
group of its own so a terminal's Ctrl-C doesn't stop it. A client that
finds no server and the lock free starts one and waits up to 5 s for it to
answer; one that finds the lock held waits up to 60 s.

A `check` request for a root:

1. waits for a check of that root in progress, if any;
2. if the root has a report and `Inputs::changed` finds nothing, answers
   with it (`reused`);
3. else checks the root, keeps the report and its inputs, and answers.

After the first check of a root, the server watches it. A change under
it (not under `target/` or `.git/`) schedules a check 50 ms after the last
change seen. The watcher only saves time: an answer is reused only once
its inputs are looked at again.

A check that fails (a broken rule, an unreadable manifest) is an error
the client prints, exiting 2, as without the server. A server that can't
be reached or fails before any diagnostics are shown falls back to a
check in the client. Once diagnostics have been printed, a lost stream
exits 2 without retrying; retrying would mix two checks in one output.

The server exits after 30 minutes without a request.

### Invariants

- A reused report is one whose every input looks as it did when the
  report was computed.
- With or without the server, a completed check has the same findings
  and exit code. The client renders both. Timings and the order of live
  diagnostics can differ; the structured report has a stable order.
- At most one server per home: the one holding the lock. A client stops
  only the server it asked, or the pid holding the lock.

### Security, privacy, and observability

The socket and the log are readable only by their user. The server reads
only the projects it's asked to check, and writes only under
`$ANVIL_HOME`. The report's JSON says whether it was reused, how long the
request took, and how long the server had waited for a check in
progress; `anvil server status` lists what it keeps.

### Rollout and validation

- Unit tests: `Inputs` sees a file changed, a file created where one was
  looked for, an entry added to a listed directory, and a file touched
  but not changed as unchanged.
- Integration tests: a check through the server, an edit, a check that
  sees it; a server of another build replaced; the server stopped.
- bench: the cached and edit scenarios through the server.

#### Measured

`bench/run.ts`, 5 runs per point, wall time of the `anvil check` process
(p50), on rust-analyzer (953 files, 882 thousand facts). The laptop is an
M4 Pro (12 cores, load 4 to 7, under `~/.bench/bench-lock`); the studio an
M1 Ultra (20 cores, load 16 to 26: another session was compiling).

| rust-analyzer | laptop | studio |
|---|---:|---:|
| in the process, cached, before the server (5e56d77) | 206 ms | 209 ms |
| in the process, cached (9ff47df) | 230 ms | 305 ms |
| through the server, unchanged | **16 ms** | **14 ms** |
| through the server, asked at once after an edit | 221 ms | 205 ms |
| through the server, asked once the edit settled | **17 ms** | **18 ms** |
| the edit settled (from the edit to the server's own check ending) | 260 ms | 254 ms |
| the server's resident memory | 277–353 MiB | 286–385 MiB |

Raw data: `bench/results/2026-11-24T17-34-*` (laptop) and
`2026-11-24T17-41-*-studio` (studio).

- **An unchanged project: 16 ms, under the 20 ms goal.** Of it, 7 ms is
  starting the binary (`anvil --version` alone), 5 ms the server looking
  at 2,285 inputs again, and 2 ms the socket, a 60 KB report and
  rendering it (`2026-11-24T17-40Z-reused-breakdown.txt`). Starting the
  process is the floor now.
- **After an edit, the check usually finds its answer ready**: 17 ms once
  the change has settled, which takes about 260 ms: FSEvents' latency, the
  50 ms the watcher waits for changes to stop, and a 200 ms check. An
  agent's turn is seconds long. Asked sooner, a check costs what it costs
  in the process.
- **Recording inputs costs nothing measurable**: the in-process gap above
  is the two runs' load and order. Alternating the two builds on cached
  rust-analyzer gives 197, 196 and 206 ms for 5e56d77 and 203, 198 and
  203 ms for 9ff47df (`2026-11-24T17-38Z-inputs-overhead.txt`).
- **The server keeps 280 to 385 MiB** for rust-analyzer: what its largest
  check needed, kept by the allocator.

## Drawbacks

- A daemon is another process to reason about when something goes wrong.
- Every read of the project goes through `Inputs`. A read that bypasses it
  is an input the server can't see change: a reused report would be
  stale. Reading files only through `Inputs` is a rule anvil checks on
  itself (`.anvil/rules/project-reads.dl`).
- Two builds of anvil sharing a home (an installed one and one in
  `target/`) replace each other's server on every check, and each check
  starts cold. A home per build would avoid it; `ANVIL_HOME` does, by hand.
- The server keeps the memory its largest check needed: the allocator
  doesn't return it to the system.

## Rationale and alternatives

### Proposed design

Validating inputs by looking again, instead of trusting the watcher, is
what makes the answer the same with and without the server: FSEvents
reports changes late and coalesced (xvp needs cookie files to know it has
seen every change before a question). Here the watcher only decides when
to start work early.

**Threads, not an async runtime.** xvp's daemon runs on tokio; anvil's
work is CPU-bound (rayon) and its server answers a handful of
connections, so it's a thread per connection, a condition variable per
project, and a thread per watched project. No signal handling either:
the OS releases the lock when the process ends, however it ends, and
the next server removes the socket left behind.

### Simpler or narrower approach

A server that checks every request from scratch saves only the process
start and the cache's reads: 244 ms becomes about 200. Reusing reports is
the point.

### Other alternatives considered

- **Trust the watcher** (xvp's cookies): correct, but needs writes into
  the worktree and waits on fseventsd, which falls seconds behind under
  load.
- **Keep graphs and resolve incrementally**: the largest win for edits,
  and the largest change; it needs a resolver that knows what each name
  depended on.

### Do nothing

Every check costs a whole check: 244 ms on rust-analyzer, twice per run.

## Prior art

- **xvp / xvpd**: the launcher, the lock with a pid, the build check, and
  the line-delimited JSON-RPC.
- **Git's index and racy-git**: a `stat` that can vouch for a file only
  once it's older than the timestamp granularity.
- **Bazel, Buck2, rust-analyzer's VFS**: every read of the inputs through
  one layer, so what a result depended on is known.

## Unresolved questions

### During implementation

- Whether to keep per-file summaries in the server's memory, so a changed
  project skips the cache's reads (about 30 ms of rust-analyzer's check).
  Not now: a check asked before an edit settles is the only one that
  pays for a check, and the cache's reads are a seventh of it.

### Out of scope

- Incremental resolution.

## Future possibilities

- Incremental resolution, keeping graphs warm.
- `anvil watch`: reports as they change, for an editor.
