# semguard

Integration: direct to main (rebase, test, fast-forward). Always push `main`
once it's green, and deploy the website whenever `sites/` changed: no need to
ask (leostera: "ALWAYS push and deploy"). Tags and releases still need asking.

Commits are [Conventional Commits](https://www.conventionalcommits.org):
`type(scope): summary`, with the crate or area as the scope (`graph`,
`lang`, `rust`, `ts`, `swift`, `csharp`, `python`, `store`, `cache`,
`check`, `server`, `cli`, `packs`, `pi`, `plugins`, `site`, `ci`, `bench`).
A body says why. Run `cargo fmt` before committing.

- A language semguard reads is one crate, `crates/semguard-lang-<language>`. Those
  summarized one file at a time (Swift, C#, Python) implement
  `semguard_lang::Frontend`; those read with a tree-sitter grammar (Go)
  implement `semguard_lang::grammar::Grammar` and are listed in `each_grammar!`
  in `semguard-check` (RFD0016); `semguard-lang` is what they share. Bump a frontend's
  `VERSION` whenever what it extracts changes.

- Extraction records what the code is; rules judge it (RFD0018). A frontend
  emits facts of the code's structure, names and types: a construct and its
  parts as written (`catch` with its `type`, `name` and `body`), never a
  verdict about it (`empty_catch`, `broad_except`, `undocumented_unsafe`).
  Every threshold, list of names, exemption and "should" is in a `.dl` file.
  A `sites.scm` constrains a tree's shape, never its text: no `#eq?`,
  `#match?` or `#any-of?` (a test checks it).
- Nor a definition (RFD0023). A frontend records where things are written
  (each construct's and comment's lines, how constructs nest and in which
  field) and counts of what's written. Which kinds nest, which comment leads
  which code, what a pattern of calls means and which lines count are
  Datalog, in the pack that needs them. A relation's documentation says
  what's written, and names no incumbent's lint.
- A rule in a language's pack ships only if semguard does that job as well as or
  better than the language's incumbent tool (golangci-lint, PMD, Clippy,
  ESLint, SwiftLint, Ruff), measured on a real project with the incumbent's
  config in `bench/incumbents/`, and the differences explained in the RFD
  (RFD0016). Rules no incumbent has (comments, the graph) are semguard's own.
- `cargo test` runs every crate's tests, including `semguard check` on semguard
  itself: the `rust` and `structure` packs, and the rules about semguard's own
  shape in `.semguard/rules/`. An error fails it; clear a warning you touch.
- Run Cargo through cargo gc (https://cargo-gc.leostera.dev): `cargo gc
  build`, `cargo gc test`, `cargo gc clippy`, and so on, so `target/` stays
  near a clean build's size instead of filling the disk.
- `cargo clippy --all-targets` is clean.
- `packs/<pack>/` are the rule packs semguard ships (RFD0010). A rule added to a
  pack is broken by its `fixture/`; `SEMGUARD_BLESS=1 cargo test -p semguard --test
  packs` rewrites `expected.txt`, which is reviewed like code.
- Releases use major.minor only: tag `main` as `vX.Y`. Cargo and npm use
  `X.Y.0` in their manifests. For each release, `.github/workflows/release.yml` builds each platform's
  archive and publishes them, which `setup-semguard` (`action.yml`) and
  `scripts/install.sh` install. Use immutable release tags for the action;
  do not create or move a major-only tag.
- Before tagging a release, run the installed-agent turn gate on both Macs
  (`bench/live-agents/`). A hook unit test alone cannot prove an agent finishes.
- Design decisions live in `docs/rfds/`.
- `packages/pi-semguard` is the pi extension; it has no build step.
- `sites/semguard.leostera.dev` is the website, a Worker: `bun test`, `bun run
  typecheck`, `bun run dev`, and `bun run deploy` from `main`.
- The top-level `README.md` and the website are for people deciding to use
  semguard: what it does for them and how to get started. No links to raw
  measurements, RFDs or internals there; those live in `bench/`, `docs/` and
  the crates. `node bench/defects-report.ts ... --site ... --readme README.md`
  regenerates both from `bench/results/`.
