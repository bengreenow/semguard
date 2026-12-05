# opencode-semguard

An [opencode](https://opencode.ai) plugin (2.3 or later) that keeps the
agent inside a project's [semguard](../../README.md) rules. Older hosts cannot
review at idle; if they load the plugin it leaves their turns unchecked.

Automatic checks run only in projects with a `semguard.toml` or a
`.semguard/rules/` directory. To opt in, run `semguard init` in your project.

When a turn starts (the person sends a prompt), the plugin records the
violations `semguard check` already reports. When the turn is about to end,
it checks again, and if the turn introduced a violation of a rule that
denies, it sends the agent back with those violations, each rule's
summary and help, and asks it to fix them before it finishes. The baseline is
single-use: corrective work can finish without starting another checker.

A violation is the same violation when it breaks the same rule about the
same things (every binding but `File` and `Line`), so moving code doesn't
count as introducing one; a second one about the same things does.
Warnings are only passed along with errors, never on their own. What the
project's baseline accepts doesn't count.

Unconfigured projects never start a checker. Each automatic hook has a one-second
budget. If the checker is missing, fails, or times out, the turn goes on.

The plugin registers two session hooks, `prompt` and
`experimental.idle`, that run `semguard hook opencode`; when it says to go
on, the plugin adds its message to the session, which keeps working
instead of going idle. If `semguard` is missing or fails, the plugin logs it
and the session goes on unchecked.

## Install

```sh
cargo install --path crates/semguard   # puts `semguard` on PATH
```

Then in `opencode.json(c)`:

```jsonc
{
  "plugins": ["opencode-semguard"]
}
```

Or a checkout: `"plugins": ["/path/to/semguard/packages/opencode-semguard"]`.

`SEMGUARD_BIN` points the plugin at an `semguard` that isn't on `PATH`.

## Develop

```sh
npm install
npm run check   # tsc
npm test        # node --test
```
