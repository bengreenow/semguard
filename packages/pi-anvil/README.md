# pi-anvil

A [pi](https://pi.dev) extension that keeps an agent inside a project's
[anvil](../../README.md) rules.

When a run starts, pi-anvil records the violations `anvil check` already
reports. When the run is about to settle, it checks again, and if the run
introduced a violation of a rule that denies, it hands the agent those
violations, with each rule's summary and help, and asks it to continue. It
does so at most three times per run, then tells the person.

A violation is the same violation when it breaks the same rule about the same
things (every binding but `File` and `Line`), so moving code doesn't count as
introducing one; a second one about the same things does. Warnings are only
passed along with errors, never on their own.

Projects without an `anvil.toml` or an `.anvil` directory, here or above, are
left alone. If `anvil check` can't run when a run starts, the run isn't
checked; if it could then and can't at the end, the agent is told what broke.

`/anvil` runs the check and shows the result.

With `anvil server` (RFD0002), the check when a run starts also has the
server watch the project, so the check when it settles is usually answered
with a report the server computed while the agent worked.

## Install

```sh
cargo install --path crates/anvil   # puts `anvil` on PATH
pi install ./packages/pi-anvil
```

pi-anvil runs the `anvil` on `PATH`, else the one `cargo install` put in
`~/.cargo/bin` (a pi started from an app may not have it on `PATH`).
`ANVIL_BIN` points it at another.

## Develop

```sh
npm install
npm run check   # tsc
npm test        # node --test
```
