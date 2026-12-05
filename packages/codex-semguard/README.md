# codex-semguard

A [Codex](https://developers.openai.com/codex) plugin that keeps the agent
inside a project's [semguard](../../README.md) rules.

Automatic checks run only in projects with a `semguard.toml` or a
`.semguard/rules/` directory. To opt in, run `semguard init` in your project.

When a turn starts (the person sends a prompt), the plugin records the
violations `semguard check` already reports. When the turn is about to end,
it checks again, and if the turn introduced a violation of a rule that
denies, it sends the agent back with those violations, each rule's
summary and help, and asks it to fix them before it finishes. The first
stop consumes the prompt's baseline: the agent receives findings once
and can then finish, even if it leaves the code unchanged.

A violation is the same violation when it breaks the same rule about the
same things (every binding but `File` and `Line`), so moving code doesn't
count as introducing one; a second one about the same things does.
Warnings are only passed along with errors, never on their own. What the
project's baseline accepts doesn't count.

A failed check is a notice, not a request for another model turn. Each
hook has a one-second deadline. If the checker is unavailable or needs
longer, the agent can finish; run `semguard check` for a full check.

The plugin is two hooks (`UserPromptSubmit` and `Stop`) that run
`semguard hook codex`, which does the work and answers in Codex's hook
protocol (Claude Code's, which Codex shares).

## Install

```sh
cargo install --path crates/semguard   # puts `semguard` on PATH
codex plugin marketplace add leostera/semguard
codex plugin add semguard@semguard
```

Codex asks you to trust a plugin's hooks before they run.

`SEMGUARD_BIN` points the hooks at an `semguard` that isn't on `PATH`.
