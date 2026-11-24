# anvil

Keep your program's shape: state what must stay true about its graph,
and check it on every change.

```prolog
% .anvil/rules/env-chokepoint.dl
% Only `config` reads environment variables.
ref(From, To, _, File, Line), startsWith(To, "std::env::var"),
!within(From, "app::config")
```

```console
$ anvil check
error[env-chokepoint]: Only `config` reads environment variables.
  --> src/server.rs:31
   = From: app::server::start, To: std::env::var
```

anvil extracts the graph of a program (its symbols, what contains what,
what refers to what) and runs your rules, written in Datalog, against it.
Every answer to a rule is a violation. Cycles between modules, a second
way to read configuration, `domain` depending on `http`, a trait with a
single implementation: each is a few lines in `.anvil/rules/`.

A rule file is a Datalog program: facts and rules of its own, then the
query. Rules can be recursive and count, and `.anvil/lib/*.dl` holds the
ones every rule shares:

```prolog
% .anvil/lib/layers.dl
layer("app::http", 3).
layer("app::domain", 2).
in_layer(S, L) :- layer(M, L), within(S, M).

% .anvil/rules/layers.dl
% Nothing refers to a layer above its own.
ref(From, To, _, File, Line), in_layer(From, A), in_layer(To, B), A < B
```

A project adopts a rule without fixing everything it finds first:
`anvil baseline` accepts what a check finds now (in
`.anvil/baseline.json`), and `anvil check --base main` holds a change
only to what `main` didn't have. Rules can ask about the base too
(`!base:ref(From, To, _, _, _)`: no new callers of `legacy`).

Where a rule needs types, `rust:method_target` says what a method call
calls, from rust-analyzer (run once per change, then kept):

```prolog
% Only `store` executes SQL.
rust:method_target(From, "sqlx::query::Query::execute", File, Line),
!within(From, "app::store")
```

It is fast enough to run after every agent turn, and `pi-anvil` does: it
hands the agent the violations its turn introduced, and the agent fixes
them before it stops.

`anvil check` asks `anvil server`, starting it if none runs: one daemon
per anvil home that keeps each project's last report and everything it
was computed from. A check of a project that hasn't changed is answered
by looking at its files again, and the server checks a project again as
soon as a change to it settles, so the check after an agent's edits
usually finds its answer ready. `--no-server`, `ANVIL_SERVER=off` and
`CI` check in the process instead; `anvil server status` says what the
server keeps.

See [RFD0001](docs/rfds/RFD0001-anvil.md) for the design,
[RFD0002](docs/rfds/RFD0002-anvil-server.md) for the server, and
[RFD0003](docs/rfds/RFD0003-more-rules.md) for programs, the newer
facts, base revisions and types.
