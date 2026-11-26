# anvil

Integration: direct to main (rebase, test, fast-forward).

Commits are [Conventional Commits](https://www.conventionalcommits.org):
`type(scope): summary`, with the crate or area as the scope (`graph`,
`rust`, `ts`, `sitter`, `store`, `cache`, `check`, `server`, `cli`, `pi`, `plugins`, `site`). A body says why. Run `cargo fmt`
before committing.

- `cargo test` runs every crate's tests, including `anvil check` on anvil
  itself with the rules in `.anvil/rules/`.
- `cargo clippy --all-targets` is clean.
- Design decisions live in `docs/rfds/`.
- `packages/pi-anvil` is the pi extension; it has no build step.
- `sites/anvil.leostera.dev` is the website, a Worker: `bun test`, `bun run
  typecheck`, `bun run dev`, and `bun run deploy` from `main`.
