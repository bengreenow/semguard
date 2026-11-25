# opencode-anvil

An [opencode](https://opencode.ai) plugin (2.3 or later) that keeps the
agent inside a project's [anvil](../../README.md) rules.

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

The plugin registers two session hooks, `prompt` and
`experimental.idle`, that run `anvil hook opencode`; when it says to go
on, the plugin adds its message to the session, which keeps working
instead of going idle. If `anvil` is missing or fails, the plugin logs it
and the session goes on unchecked.

## Install

```sh
cargo install --path crates/anvil   # puts `anvil` on PATH
```

Then in `opencode.json(c)`:

```jsonc
{
  "plugins": ["opencode-anvil"]
}
```

Or a checkout: `"plugins": ["/path/to/anvil/packages/opencode-anvil"]`.

`ANVIL_BIN` points the plugin at an `anvil` that isn't on `PATH`.

## Develop

```sh
npm install
npm run check   # tsc
npm test        # node --test
```
