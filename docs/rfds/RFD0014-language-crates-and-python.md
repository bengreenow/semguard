# RFD0014 - Language crates, and Python with Ruff's parser

- Feature Name: `language_crates`
- Status: Accepted (by `leostera`, 2026-11-27, asking for Python read with Ruff's parser as oxc reads TypeScript, and "we probably want to have crates like anvil-lang-{lang} that implement support for that language")
- Author: `leostera`
- Start Date: `2026-11-27`
- Updated: `2026-11-27`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

Every language anvil reads is one crate, `anvil-lang-<language>`:

| crate | parser | was |
| --- | --- | --- |
| `anvil-lang-rust` | syn | `anvil-rust` |
| `anvil-lang-ts` | oxc | `anvil-ts` |
| `anvil-lang-swift` | tree-sitter-swift | half of `anvil-sitter` |
| `anvil-lang-csharp` | tree-sitter-c-sharp | half of `anvil-sitter` |
| `anvil-lang-python` | Ruff's `ruff_python_parser` | new |

The languages that are summarized one file at a time (Swift, C#, Python)
implement `anvil_lang::Frontend`. `anvil-lang` is what they share:

- the summary format and its facts;
- the extractor's walk state;
- layouts and loading;
- name resolution, which asks the language how to look names up.

Python gets a pack of 29 rules.

## Motivation

Python is the language agents write most, and anvil didn't read it.

`anvil-sitter` read Swift and C# behind one `Language` enum. Its resolver
built one index, with Swift's maps and C#'s side by side, and matched on the
language 17 times. A third language would have needed a third arm in each of
those places. A language's support should be one crate: what it parses with,
the unit a file belongs to, and how it names things.

## Goals

- One crate per language, named for it.
- A summarized language is the code that's its own; what isn't its own is
  shared, not copied.
- Python's graph:
  - its modules and what they declare;
  - names resolved through imports (relative ones too), `self` and `*`
    imports.
- Python's syntax, for rules that read one file at a time.
- A Python pack that fires on agent slop, not on idiomatic Python.

## Non-goals

- **Types.** `x.save()` on a value is resolved by the method's name, as in
  Swift and C#.
- **`.pyi` stubs.** A stub next to its module would declare everything
  twice.
- **Instance attributes** assigned in `__init__` (`self.x = ...`), as
  declarations.

## Guide-level explanation

```toml
[project]
languages = ["python"]    # or detected: pyproject.toml, setup.py, setup.cfg, requirements.txt

[rules]
packs = ["python", "structure"]
```

A Python file's unit is its **source root**: the nearest directory above it
that isn't a package, meaning one without an `__init__.py`. Its module is its
path from there:

- `src/app/models.py` is `app.models` in `py:src`;
- `src/app/__init__.py` is `app`;
- `tests/test_x.py` is `test_x` in `py:tests`, which is how pytest imports
  it.

Names resolve the way Python looks them up:

- a module's own top-level declarations;
- what its imports bind;
- what a `*` import brings in;
- `self.x` and `cls.x` as the enclosing class's member.

An import stands for its absolute path:

- `from ..models import User` makes `User` stand for `app.models.User`;
- `import numpy as np` makes `np.array` stand for `numpy.array`.

That path names the project's module with the longest prefix of it, then
that module's members, or what that module imports by that name: a
re-export, as a package's `__init__.py` makes (`from httpx import Client` is
`httpx._client.Client`), followed through `*` imports too and at most 4
deep. What isn't the project's is recorded by the same path (`os.getcwd`,
`numpy.array`). A name in a class body doesn't name the class's
members, unlike in Swift and C#.

A file is a `module` symbol, not a `file` as in Swift and C#, where a file
sees its whole module: a Python module sees what it imports, so two that
import each other are a cycle (`structure/no-module-cycles`).

`py:*` has the relations every summarized language has (`lines`, `nesting`,
`params`, `param`, `returns`, `modifier`, `syntax`, `call`, `argument`,
`import`, `inherits`, `comment`, `comment_word`, `comment_code_word`):

- A decorator is a `modifier` (`@property`), and so is `async`.
- A docstring is a `doc` comment.
- A relative import keeps its dots (`..models.User`).
- `py:syntax` has `bare_except`, `broad_except`, `empty_except`,
  `mutable_default`, `star_import`, `global`, `nonlocal`, `assert`,
  `placeholder_body` and `not_implemented`.

```prolog
% No `except` that catches everything and does nothing.
everything(File, Line) :- py:syntax(_, bare_except, File, Line).
everything(File, Line) :- py:syntax(_, broad_except, File, Line).
py:syntax(_, empty_except, File, Line), everything(File, Line)
```

## Reference-level explanation

### Architecture and boundaries

```
anvil-check ── Summarizes (LANGUAGE, is_read) ─┐
                                               ▼
anvil-lang-swift ─┐                     anvil-lang: Frontend, Project<F>, load::<F>,
anvil-lang-csharp ├─ impl Frontend ───▶ facts::<F>, resolve::<F::Scopes>, Extractor,
anvil-lang-python ┘                     sitter (feature "tree-sitter")
```

**`Frontend`.** It has:

- constants: `NAME` (the cache key), `PREFIX` (relations and unit ids),
  `EXTENSIONS`, `SKIPPED` directories, `SYNTAX` relations, `SITES` and
  `VERSION`;
- `summarize(text)`;
- `is_marker(name)`, the files that say where a unit is (`.csproj`,
  `__init__.py`);
- `unit(path, markers, root)`;
- `type Scopes`.

**`resolve::Scopes`.** This is how a language looks names up:

- the key that makes declarations one type (`Key`);
- what a unit is (`module`, `project`, `package`);
- whether a type's members are in scope unqualified;
- indexing a file and its top-level declarations;
- what a file's imports bring in, and what an import refers to;
- aliases;
- the lookup outside types (`top`), given a `Named::Written` or
  `Named::Aliased` path.

The shared resolver does the rest: placing symbols, the families of types
(extensions, `partial` parts, a Python module's members), members along a
path, methods by name, and externals.

**The syntax relations** come from one macro, `syntax_relations!("py")`, in
one order, so the shared fact writer finds each by its position. A language
adds its own after those (`cs:namespace`).

**The walk state.** `Extractor` takes a `Span` (its first line and how many
it covers), not a tree-sitter node. `anvil_lang::sitter`, behind the
`tree-sitter` feature, adds parsing, `Span` from a node, C-family comments,
and `outline` for the examples. Python uses `enter`/`leave` and
`deepen`/`undeepen`, because its walker carries state the closures can't:
the line index, docstrings, and what lambdas and comprehensions bind.

**`anvil-check`.** It checks each summarized language as its own project:

- its own cache, keyed `swift`, `csharp` and `python`;
- its own units;
- its stages, `<name>.load`, `<name>.resolve` and `<name>.files`.

`Summarizes` maps a frontend to the checker's `Language`. Every place that
lists languages is one arm per language, so the compiler finds a missing one.

### Python

The summary comes from `ruff_python_parser::parse_unchecked`, which recovers
from errors: a file that doesn't parse is summarized around the first error
(`error: "doesn't parse at line N"`).

**Declarations:**

- classes;
- functions: a class's are methods, and its `__init__` is its constructor;
- what a module assigns (variables);
- what a class body assigns (fields);
- `type X = ...` aliases.

**Locals.** These are parameters, what a function assigns, and what a
lambda, a comprehension, `except ... as`, `with ... as`, a `for` or a `match`
pattern binds. A local isn't a name of the project's; a method called on one
is resolved by its name.

**Nesting.** `if`, `for`, `while`, `with`, `try`, each `except` and each
`match` case nest one deeper; `elif` and `else` don't.

**Ruff's crates are pinned exactly**, `=0.0.23`. Astral publishes them each
week as internal components (owner `astral-crates-bot`), and any release may
change their API, so they move together and on purpose.

### The Python pack

There are 29 rules, cited to Ruff's codes where Ruff has one:

- **8 errors:**
  - `no-bare-except` (E722)
  - `no-swallowed-exceptions` (S110, narrowed)
  - `no-mutable-defaults` (B006)
  - `no-placeholder-bodies`
  - `no-breakpoint` (T100)
  - `no-eval` (S307, S102)
  - `no-star-imports` (F403)
  - `no-requests-without-timeout` (S113)
- **Warnings:**
  - `no-print` (T201)
  - `no-broad-except` (BLE001)
  - `no-assert-in-library` (S101)
  - `no-global-statement` (PLW0603)
  - `no-any` (ANN401)
  - `no-blanket-type-ignore` (PGH003)
  - `no-blanket-noqa` (PGH004)
  - `no-utcnow` (DTZ003, DTZ004)
  - `deep-nesting`
  - `function-size`
  - the 11 comment rules every language pack has (2 of them off).

The rules were checked against four projects, and four were narrowed where
they fired on idiomatic Python:

| rule | before | after | why |
| --- | --- | --- | --- |
| `no-requests-without-timeout` | 116 on requests | 0 | all were in `tests/` |
| `no-swallowed-exceptions` | 245 on Django | 8 | `except KeyError: pass` names what it expects; a silent `except:` or `except Exception:` doesn't |
| `no-placeholder-bodies` | 190 on Django | 32 | a method's `raise NotImplementedError` is a base class's for subclasses to override; a no-op that says why (a docstring, a comment that isn't a `TODO`) is meant |
| `no-print`, `no-assert-in-library` | 24 and 112 on fastapi | 1 and 71 | `docs_src/` is documentation's code |

### Invariants

- **No language arm in shared code.** Nothing in `anvil-lang` names a
  language. The self-check's `no-module-cycles` holds over its modules:
  `frontend`, `unit`, `layout`, `resolve` and `facts`.
- **The split changed nothing for Swift and C#.** The only intended
  difference is that an external named through an alias is recorded by what
  the alias stands for; see Validation.
- **Bump a frontend's `VERSION`** whenever what it extracts changes. Its
  cache is keyed by its `NAME` and `VERSION`.

### Validation

**Swift and C# are unchanged.** Before and after the split, on Alamofire,
swift-nio, jellyfin and Newtonsoft.Json, with the language's pack and
`structure`, these are the same row for row:

| project | files | violations | core fact lines |
| --- | --- | --- | --- |
| Alamofire | 101 | 381 | 40,827 |
| swift-nio | 558 | 1,800 | 218,264 |
| jellyfin | 2,292 | 3,422 | 228,251 |
| Newtonsoft.Json | 951 | 2,586 | 157,882 |

The core facts compared are `symbol`, `ref`, `parent`, `module_of` and
`defined_at`.

**Aliases.** After that, recording externals by an alias's target changed
11,746 `ref` rows of Newtonsoft.Json and 97 fact lines of jellyfin; their
violations didn't change.

- Newtonsoft.Json's test files say `using Assert =
  Newtonsoft.Json.Tests.XUnitAssert;`. Its `Assert.AreEqual` is now
  `Newtonsoft.Json.Tests.XUnitAssert.AreEqual`, not `Assert.AreEqual`.
- `XUnitAssert` is declared inside `#if` branches that tree-sitter-c-sharp
  doesn't parse, so it isn't the project's. That was already the case.

**Python, on four projects.** These are anvil's release build with the
`python` and `structure` packs, as single runs on an M4 Pro under load 7 to
11:

| project | rev | files | first check | warm | violations | errors |
| --- | --- | --- | --- | --- | --- | --- |
| requests | `3c7baaa` | 37 | 1.31 s | 0.15 s | 121 | 9 |
| httpx | `e347fb5` | 60 | 0.07 s | 0.02 s | 144 | 20 |
| fastapi | `05e6df7` | 1,233 | 0.36 s | 0.14 s | 468 | 26 |
| django | `c896b3e` | 2,941 | 1.70 s | 0.80 s | 1,568 | 313 |

Most errors are cycles: 8, 17, 14 and 250 of them, mostly through `if
TYPE_CHECKING:` imports and package re-exports. Those modules are still
coupled, and a project accepts the ones it has with `anvil baseline`, as in
the other languages.

**Re-exports.** Following re-exports changed what calls resolve to. A call
that resolved to a module, which is what a re-exported name used to resolve
to, went from 885 to 0 on httpx, 25,645 to 24 on Django, 352 to 71 on
requests and 3,616 to 1,389 on fastapi. No violation counts moved. The
calls left are re-exports of names that aren't the project's: fastapi's
`testclient.py` is `from starlette.testclient import TestClient`.

On Django, hyperfine gives these medians:

| check | median |
| --- | --- |
| first, from an empty home (5 runs) | 1.65 s |
| warm (7 runs) | 0.78 s |
| after a one-file edit (7 runs) | 0.84 s |
| after a one-file edit, through the server (7 runs) | 0.74 s |

Of the warm check:

- `python.load` takes 423 ms: reading 2,941 summaries from the cache, 22 MB,
  one file each;
- `python.resolve` takes 101 ms;
- the rules take 118 ms.

C# is the same per file: `csharp.load` takes 251 ms for jellyfin's 2,292
files.

The release binary is 31.0 MB, up from 29.1 MB (+2.0 MB) for Ruff's parser
and AST.

**Tests:**

- `anvil-lang-python/tests/python.rs` covers summaries (declarations,
  sites, imports, locals, comments and parse errors), a file's facts against
  the project's, and resolution through relative imports, `from pkg import
  module`, `import a.b as m`, `self` and bases.
- The pack's fixture breaks each of the 29 rules, and keeps quiet on:
  abstract methods, a `Protocol`, a base method that raises
  `NotImplementedError`, a documented no-op, `except KeyError: pass`,
  `timeout=`, scoped `type: ignore[...]` and `noqa: E501`, tests, scripts,
  and an `__init__.py`'s `*` import.

## Drawbacks

- **Ruff's crates are internal and weekly.** Updating them means reading
  their changes. They're pinned so that this happens only on purpose.
- **Cache loading.** The summary cache is one file per summary. Loading is
  over half of a warm check on large Python and C# projects (see
  Validation), and the server doesn't keep summaries in memory yet.
- **Units are source roots, not packages.** A file's symbol is its unit's
  child. Packages don't nest in the graph, so `module_of` lifts a
  declaration to its file and source root, not to its package.

## Rationale and alternatives

- **tree-sitter-python**, behind the existing kit: it's untyped nodes and
  strings, where Ruff's AST has a typed node per construct. Ruff's parser is
  the one Ruff and ty use, keeps up with the language (`type` aliases,
  `match`, PEP 695 generics), and recovers from errors.
- **RustPython's parser** (`rustpython-parser`): Ruff forked it, and the
  parser is maintained in Ruff now. `rustpython-parser`'s last release is
  0.4.0, from August 2024.
- **A git dependency on Ruff, or vendoring it:** crates.io has Astral's own
  releases, and pinning them gives the same control without a copy.
- **Keeping `anvil-sitter` and adding a third arm to each match** is what
  this RFD removes.
- **A trait object instead of generics** for `Frontend`: the analysis is
  generic once per language at three call sites, and a trait object would
  need boxed summaries and dynamic dispatch in the resolver's hot loop.

## Unresolved questions

- Should `self.x = ...` in `__init__` declare a field, so that
  `self.x.save()` resolves through the attribute's assigned class?
- Should `.pyi` stubs, when they're all there is (typeshed-style
  packages), be read in place of modules?

## Future possibilities

- The server keeps each summarized language's summaries in memory, so a
  warm check reads only the files that changed.
- One cache file per tree instead of one per summary.
- Packages as symbols between a source root and its modules.
- A re-export of a name that isn't the project's recorded by its own path
  (`starlette.testclient.TestClient`), not as its re-exporting module.
- A defect benchmark with a Python target against Ruff (`bench/defects.ts`).
