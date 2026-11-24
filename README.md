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

It is fast enough to run after every agent turn, and `pi-anvil` does: it
hands the agent the violations its turn introduced, and the agent fixes
them before it stops.

See [RFD0001](docs/rfds/RFD0001-anvil.md) for the design.
