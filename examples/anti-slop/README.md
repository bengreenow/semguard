# anti-slop, in Datalog

Dillon Mulroy's [anti-slop](https://github.com/dmmulroy/anti-slop) oxlint rules (18
generic, 5 for Effect), ported to anvil rules over TypeScript's syntax facts. Each rule
reads as what it checks:

```prolog
% No "shape" in symbol names.
ts:identifier(Name, Role, File, Line), Role != member, matchesRegex(Name, "(?i)shape")
```

To check a project with them, point its `anvil.toml` at this pack:

```toml
[rules]
dir = "path/to/examples/anti-slop/rules"
lib = "path/to/examples/anti-slop/lib"
```

`effect/rules` are the Effect ones; `variants/` are rules with one of anti-slop's options
set (`allowInTypeGuards`, a safety comment's marker).

## What they find

What anti-slop finds, as anti-slop sees it: one file at a time, and with its quirks (a
rest parameter's type isn't seen; a name a pattern binds out of a `const` is that
`const`'s whole value).

- `parity/cases.jsonl` is every RuleTester case of anti-slop at `63dbb09f`, read by
  `parity/capture.mjs`; `crates/anvil/tests/anti_slop.rs` checks each one (424 of 427:
  three are about removing blank lines, which anvil doesn't do).
- On two TypeScript repositories of 2,000 and 30,000 files, anvil and anti-slop (oxlint
  1.78) report the same places, rule by rule: 15,541 and 210,540, none apart.

The cases are anti-slop's, under its MIT license (`parity/LICENSE-anti-slop`).
