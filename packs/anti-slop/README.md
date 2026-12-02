# anti-slop, in Datalog

Dillon Mulroy's [anti-slop](https://github.com/dmmulroy/anti-slop) oxlint rules (18
generic, 5 for Effect), ported to semguard rules over TypeScript's syntax facts. Each rule
reads as what it checks:

```prolog
% No "shape" in symbol names.
ts:identifier(Name, Role, File, Line), Role != member, matchesRegex(Name, "(?i)shape")
```

To check a project with them, turn the pack on in its `semguard.toml`:

```toml
[rules]
packs = ["anti-slop"]
# The 5 Effect rules are off unless named:
warn = ["anti-slop/prefer-effect-match"]
```

`variants/` are rules with one of anti-slop's options set (`allowInTypeGuards`, a
safety comment's marker). They aren't part of the pack; copy one into `.semguard/rules` to
use it.

## What they find

What anti-slop finds, as anti-slop sees it: one file at a time, and with its quirks (a
rest parameter's type isn't seen; a name a pattern binds out of a `const` is that
`const`'s whole value).

- `parity/cases.jsonl` is every RuleTester case of anti-slop at `63dbb09f`, read by
  `parity/capture.mjs`; `crates/semguard/tests/anti_slop.rs` checks each one (424 of 427:
  three are about removing blank lines, which semguard doesn't do).
- On two TypeScript repositories of 2,000 and 30,000 files, semguard and anti-slop (oxlint
  1.78) report the same places, rule by rule: 15,541 and 210,540, none apart.

The cases are anti-slop's, under its MIT license (`parity/LICENSE-anti-slop`).
