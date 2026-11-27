# RFD0015 - No base revisions: anvil checks the project as it is

- Feature Name: `no_base_revisions`
- Status: Accepted (by `leostera`, 2026-11-27, "what's --base for? like anvil shouldn't do anything about missing deps it's the users responsibility to set up their project", then "no need for --base i think")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

`anvil check --base <revision>` is gone, and with it the `base:` relations
rules could read, the `existing` status, and setup-anvil's `base` input.
anvil checks one tree: the project's, as the person set it up. A project
adopts a rule with `anvil baseline` (RFD0003), which is now the only way a
violation the project already had doesn't fail a check.

This replaces RFD0003's "Revisions" and RFD0013's `base` input and
base fetch.

## Motivation

`--base` extracted the base commit's tree with `git archive` into anvil's
home and analyzed it beside the project. That tree is a copy anvil made,
not a project anyone set up: it has no `node_modules`, no build scripts
run, nothing a project's own setup puts there. A TypeScript project whose
tsconfigs extend a package (n8n's extend `@n8n/typescript-config`)
resolves its imports in the working tree and not in the base, so the two
analyses differ for reasons that aren't the change.

Making the base tree work would have meant anvil installing dependencies,
or guessing around their absence: the workarounds a check must not make.
Setting a project up is its owner's job, and anvil reads what's there.

Without the base, what's left of its job is done already:

- **Only new violations fail.** `.anvil/baseline.json` accepts what a
  project has now, by identity (rule and bindings, not lines), and says
  which accepted ones are gone. A pull request's check fails on what it
  adds that the baseline doesn't have.
- **Ratchets** ("no new callers of `legacy`") are a rule plus a baseline:
  the rule finds every caller, the baseline accepts today's.

## Design

Removed:

- `anvil check --base`, `anvil_cache::base` (the `git archive`
  checkout), `Project::analyze_base`, and a base's database name.
- `base:` relations: `Relations::known` names only what anvil produces,
  `Rule::needs_base` and the `skipped` rules a check couldn't run.
  `store::Facts` (a project's facts and a base's) is a `&FactSet` again,
  `evaluate::Databases` one `Option<Reader>`, and `database::Combined`
  reads one database.
- `Status::Existing`: a violation is `new` or `baselined`. The JSON
  report loses `counts.existing`, `skipped`, `base` and `timings.base`;
  pi-anvil and `anvil.d.ts` follow.
- `anvil_scip::Scip::index`'s target directory, which only a base tree
  needed (to reuse the project's built dependencies).
- setup-anvil's `base` input and `scripts/check.sh`'s fetch of the base
  commit. The action checks the working tree; the steps before it set the
  project up, as its build does.

Kept: `anvil baseline`, `gone`, and everything a check reads of the
project's own tree.

## Drawbacks

- A baseline is a file to commit and keep current; `--base` needed none.
  It's also what a reviewer reads, and the check says when it shrinks.
- A rule can't ask about the past (`!base:ref(...)`) for anything a
  baseline can't express. No rule anvil ships did.
