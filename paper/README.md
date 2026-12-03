# semguard papers

Two companion single-column LaTeX papers, typeset like Spock's
(`article`, `mathpazo` + `inconsolata`, `booktabs`, TikZ):

1. **`semguard.tex` → `semguard.pdf`** (<https://semguard.leostera.dev/paper.pdf>)
   *semguard: Whole-Program Datalog Rules at Every Agent Turn*. The systems paper:
   rules and packs, facts not verdicts, the one pipeline, two tiers of facts and scope
   inference, what makes a turn cost only what it changed, the server and its Spock
   models, 50 languages and the WASI build, and measurements against the incumbents.

2. **`locality.tex` → `locality.pdf`** (<https://semguard.leostera.dev/locality.pdf>)
   *Locality-Scoped Datalog: Whole-Program Code Rules at the Cost of an Edit*. The small
   formal core: relation localities and scope inference, memo soundness for file rules
   (and why mixed scopes break every per-file key), and replay soundness for name
   resolution under lookup sets and a backward import closure. Checked by
   `specs/file_rule_memo.spock` and `specs/resolution_replay.spock`.

## Not final

- `numbers.tex` holds every count that changes as rule packs land (rules, packs,
  languages, the commit). They render in orange until they're final.
- Numbers marked † must be measured again. The systems paper's appendix lists what
  and how.

## Citing this work

Also available as GitHub's **Cite this repository** button, from
[`CITATION.cff`](../CITATION.cff).

```bibtex
@misc{ostera2026semguard,
  author       = {Leandro Ostera},
  title        = {semguard: Whole-Program Datalog Rules at Every Agent Turn},
  howpublished = {Technical Report, \url{https://semguard.leostera.dev/paper.pdf}},
  year         = {2026}
}

@misc{ostera2026locality,
  author       = {Leandro Ostera},
  title        = {Locality-Scoped Datalog: Whole-Program Code Rules at the Cost of an Edit},
  howpublished = {Technical Report, \url{https://semguard.leostera.dev/locality.pdf}},
  year         = {2026}
}
```

## Build

```sh
brew install tectonic
tectonic -X compile semguard.tex
tectonic -X compile locality.tex
```

The models the papers report:

```sh
cargo install --locked spock-cli   # 0.10.0
spock test specs/                  # 22 models, ~1-2 min, mostly resolution_replay
```
