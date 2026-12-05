# pi-semguard

A [pi](https://pi.dev) extension that keeps an agent inside a project's
[semguard](../../README.md) rules.

Automatic checks run only in projects with a `semguard.toml` or a
`.semguard/rules/` directory. To opt in, run `semguard init` in your project.

When a run starts, pi-semguard records the violations `semguard check` already
reports. When the run is about to settle, it checks again, and if the run
introduced a violation of a rule that denies, it hands the agent those
violations, with each rule's summary and help, and asks it to continue once.
Corrective work can finish without another check or another copy of the same findings.

A violation is the same violation when it breaks the same rule about the same
things (every binding but `File` and `Line`), so moving code doesn't count as
introducing one; a second one about the same things does. Warnings are only
passed along with errors, never on their own.

Unconfigured projects never start a checker. Each automatic check has a one-second
budget; if it fails or times out, pi lets the run finish without asking the model
to repair the checker. On macOS/Linux a timeout or cancellation stops the checker's
process group and discards its output, even if a helper holds the pipes open.
Use `/semguard` to check explicitly with a longer budget.

With `semguard server` (RFD0002), the check when a run starts also has the
server watch the project, so the check when it settles is usually answered
with a report the server computed while the agent worked.

## Install

```sh
cargo install --path crates/semguard   # puts `semguard` on PATH
pi install ./packages/pi-semguard
```

pi-semguard runs the `semguard` on `PATH`, else the one `cargo install` put in
`~/.cargo/bin` (a pi started from an app may not have it on `PATH`).
`SEMGUARD_BIN` points it at another.

## Develop

```sh
npm install
npm run check   # tsc
npm test        # node --test
```
