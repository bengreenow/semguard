# claude-anvil

A [Claude Code](https://code.claude.com) plugin that keeps the agent inside
a project's [anvil](../../README.md) rules.

When a turn starts (the person sends a prompt), the plugin records the
violations `anvil check` already reports. When the turn is about to end,
it checks again, and if the turn introduced a violation of a rule that
denies, it sends the agent back with those violations, each rule's
summary and help, and asks it to fix them before it finishes. It does so
at most three times a turn, then tells the person.

A violation is the same violation when it breaks the same rule about the
same things (every binding but `File` and `Line`), so moving code doesn't
count as introducing one; a second one about the same things does.
Warnings are only passed along with errors, never on their own. What the
project's baseline accepts doesn't count.

Projects without an `anvil.toml` or an `.anvil` directory, here or above,
are left alone. If `anvil check` can't run when a turn starts, the turn
isn't checked; if it could then and can't at the end, the agent is told
what broke.

The plugin is two hooks (`UserPromptSubmit` and `Stop`) that run
`anvil hook claude`, which does the work and answers in Claude Code's
hook protocol. It also gives Claude anvil's MCP server (`anvil mcp`),
whose one tool runs Claude's scripts against anvil, so it can ask what the
project's rules are and why, which relations a rule reads, and what a
draft rule finds, and keep only what it needs of a check.

## Install

```sh
cargo install --path crates/anvil   # puts `anvil` on PATH
```

Then, in Claude Code:

```
/plugin marketplace add leostera/anvil
/plugin install anvil@anvil
```

Or, for one session from a checkout: `claude --plugin-dir packages/claude-anvil`.

`ANVIL_BIN` points the hooks at an `anvil` that isn't on `PATH`.
