# anvil

Integration: direct to main (rebase, test, fast-forward).

Commits are [Conventional Commits](https://www.conventionalcommits.org):
`type(scope): summary`, with the crate or area as the scope (`graph`,
`rust`, `ts`, `sitter`, `store`, `cache`, `check`, `server`, `cli`, `packs`, `pi`, `plugins`, `site`, `ci`, `bench`). A body says why. Run `cargo fmt`
before committing.

- `cargo test` runs every crate's tests, including `anvil check` on anvil
  itself: the `rust` and `structure` packs, and the rules about anvil's own
  shape in `.anvil/rules/`. An error fails it; clear a warning you touch.
- `cargo clippy --all-targets` is clean.
- `packs/<pack>/` are the rule packs anvil ships (RFD0010). A rule added to a
  pack is broken by its `fixture/`; `ANVIL_BLESS=1 cargo test -p anvil --test
  packs` rewrites `expected.txt`, which is reviewed like code.
- A release is a tag `v<version>` of `main` whose version is the workspace's
  in `Cargo.toml`: `.github/workflows/release.yml` builds each platform's
  archive and publishes them, which `setup-anvil` (`action.yml`) and
  `scripts/install.sh` install. Move the `v0` tag to the newest `v0.x.y`.
- Design decisions live in `docs/rfds/`.
- `packages/pi-anvil` is the pi extension; it has no build step.
- `sites/anvil.leostera.dev` is the website, a Worker: `bun test`, `bun run
  typecheck`, `bun run dev`, and `bun run deploy` from `main`.
