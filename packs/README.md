# Rule packs

The rules semguard ships, compiled into the binary. A project turns a pack on in
`semguard.toml`, and its rules are checked with the project's own
([RFD0010](../docs/rfds/RFD0010-rule-packs.md)):

```toml
[rules]
packs = ["swift", "structure"]
deny = ["swift/no-print"]             # a warning in the pack; an error here
off = ["swift/one-type-per-file"]
```

| pack | rules | what it checks |
| --- | --- | --- |
| [rust](rust) | 51 | What Microsoft's Rust guidelines, the Rust skills and agent rules ask that `rustc` and clippy's defaults don't check: `unwrap` and panics outside tests, string errors, `_` arms, glob imports, `unsafe` without `SAFETY`, `&String` parameters, unnamed tuples, free functions that want to be methods, swappable primitive arguments, string-typed kinds. |
| [typescript](typescript) | 43 | What the TypeScript skills and de-slop tools ask that `tsc` doesn't check: `any`, `as`, `!`, `@ts-ignore`, `.only` tests, `console`, empty `catch`, barrels. |
| [swift](swift) | 44 | What the Swift, SwiftUI and Swift Concurrency skills ask: `!`, `try!`, `as!`, GCD, `@unchecked Sendable`, `ObservableObject`, `AnyView`, deprecated modifiers. |
| [csharp](csharp) | 49 | What the .NET skills and slopwatch ask: `async void`, `.Result`, `catch {}`, `throw ex;`, `#pragma warning disable`, `== null`, skipped tests, `DateTime.Now`, `new HttpClient()`. |
| [python](python) | 46 | What Ruff's rules ask that matters most when an agent writes the code: bare and silent `except`, mutable defaults, placeholder bodies, `Any`, `breakpoint()`, `print`, `requests` without `timeout`, blanket `type: ignore` and `noqa`. |
| [go](go) | 46 | What Effective Go, Uber's Go style guide and golangci-lint ask that the compiler doesn't check: `panic` and exits in libraries, prints left in, `if err != nil {}`, `context.TODO()`, sleeps in tests, bare `//nolint`. |
| [java](java) | 43 | What Effective Java, PMD, Checkstyle and Sonar ask that the compiler doesn't check: empty and broad `catch`es, `throws Exception`, `printStackTrace()`, `System.out` and `System.exit` in libraries, sleeps in tests, placeholder bodies, `@SuppressWarnings("all")`. |
| [php](php) | 39 | Error suppression (`@`), `eval`, empty catches, `global`, `goto`, leftover debug dumps (`var_dump`, `dd`), `exit`/`die` in libraries, deep nesting, and oversized functions. |
| [ruby](ruby) | 37 | Inline `rescue` modifiers, empty `rescue` blocks, `eval` family, custom `$global` variables, leftover debugger calls (`binding.pry`, `byebug`, `debugger`), `sleep` in tests, deep nesting, and oversized methods. |
| [bash](bash) | 33 | `rm -rf "$dir/"*` when `dir` is empty, `[ -n $x ]` (always true), unquoted arguments to `rm`/`mv`/`chmod`, `for` over `ls`, `local x=$(cmd)` hiding a failure, `chmod 777`, fixed `/tmp` names, `curl \| sh`, `read` without `-r`, unchecked `cd`, `eval`, backticks, `sudo` in scripts. |
| [kotlin](kotlin) | 34 | Unsafe `!!` not-null assertions, empty catches, catching `Throwable`/`Error`, `println` in libraries, `@Suppress("ALL")`, `Thread.sleep` in tests, deep nesting, and oversized functions. |
| [ocaml](ocaml) | 25 | `Obj.magic`, `failwith`/`invalid_arg` in libraries, `assert false`, `ignore`, leftover `print_endline`/`Printf.printf`, deep nesting, and oversized functions. |
| [erlang](erlang) | 26 | `-compile(export_all)`, legacy `catch`, `list_to_atom`/`binary_to_atom` atom leaks, leftover `io:format`, `timer:sleep` in tests, deep nesting, and oversized functions. |
| [elixir](elixir) | 29 | Leftover `IO.inspect`/`dbg`/`IEx.pry`, `String.to_atom`/`List.to_atom`, `Code.eval_string`, `Process.sleep` in tests, deep nesting, and oversized functions. |
| [haskell](haskell) | 26 | `unsafePerformIO`/`unsafeCoerce`, `undefined`/`error` placeholders, partial list functions (`head`/`tail`/`fromJust`), `Debug.Trace`, `putStrLn` in libraries, `threadDelay` in tests, deep nesting, and oversized functions. |
| [lean](lean) | 23 | Unfinished `sorry`, unverified `axiom`, `admit` tactic, soundness escape hatches (`unsafe`/`native_decide`/`implemented_by`), leftover `dbg_trace`, deep nesting, and oversized definitions. |
| [zig](zig) | 28 | `std.debug.print`, `unreachable`, `@panic`, `@cImport`, empty or `unreachable` `catch`, deep nesting, and oversized functions. |
| [lua](lua) | 27 | Leftover `print`, `load`/`loadstring`/`dofile`, `goto`, `debug.*`, implicit top-level globals, deep nesting, and oversized functions. |
| [proto](proto) | 22 | Legacy `proto2`, `[deprecated = true]` fields, `google.protobuf.Any`, missing `package`, and oversized messages. |
| [gleam](gleam) | 22 | `todo`, `panic`, `echo`, `io.debug`/`io.println`, `let assert` in libraries, deep nesting, and oversized functions. |
| [julia](julia) | 23 | `eval`, `println`/`@show`, `global` state, empty `catch`, `sleep` in tests, deep nesting, and oversized functions. |
| [nix](nix) | 27 | `with` scope pollution, `rec { ... }`, impure `<nixpkgs>` channel paths, `builtins.trace`, `abort`/`throw`, and deep nesting. |
| [odin](odin) | 23 | `fmt.println`, `panic`/`unimplemented`, `transmute`, `using` scope pollution, `time.sleep` in tests, deep nesting, and oversized procedures. |
| [datalog](datalog) | 17 | Empty rule bodies, negation-only unsafe rules, self-negating unstratifiable rules, and wide rules. |
| [prolog](prolog) | 19 | Cuts (`!`), dynamic `assert`/`retract`, `write`/`writeln` debug output, `halt`, `fail`, and oversized clauses. |
| [rescript](rescript) | 22 | `Obj.magic`, `%raw`, `Js.log`/`Console.log`, `assert(false)`, `Js.Exn.raiseError`, deep nesting, and oversized bindings. |
| [sql](sql) | 26 | Every dialect: `= NULL`, `NOT IN (SELECT ...)`, `SELECT *`, `DELETE`/`UPDATE` without `WHERE`, `DROP TABLE` and `DROP COLUMN`, `TRUNCATE`, `NATURAL JOIN`, `GRANT ALL`, tables without a primary key. |
| [sql-postgres](sql-postgres) | 8 | PostgreSQL migrations that lock or break a live table (indexes without `CONCURRENTLY`, `NOT NULL` columns without a default, foreign keys without `NOT VALID`, type changes, renames), and `timestamp`, `char(n)`, `money`. |
| [sql-tsql](sql-tsql) | 2 | SQL Server: `NOLOCK` and `READ UNCOMMITTED`, and the deprecated `text`, `ntext` and `image`. |
| [spock](spock) | 17 | Placeholder `_` holes, empty `model` blocks, trivially true invariants, deep nesting, and oversized actions/functions. |
| [toml](toml) | 19 | Keys and tables written twice, Cargo and Poetry dependencies on any version (`*`), git dependencies without a `rev` or `tag`, `http://` URLs. |
| [yaml](yaml) | 26 | GitHub workflows that run what a stranger wrote (`${{ }}` in `run:`, an action's inputs pasted into its scripts, `pull_request_target` checkouts, `curl \| sh`), `if:` conditions that are always true, unpinned actions, `write-all` tokens, privileged Kubernetes containers, images without a version (`:latest`, no tag), `http://` URLs, YAML 1.1 `yes`/`no` booleans. |
| [json](json) | 8 | Duplicate keys, `package.json` dependencies on any version (`*`, `latest`), install scripts in published packages, TypeScript's `strict` turned off, `http://` URLs. |
| [zsh](zsh) | 30 | `rm -rf "$dir/"*` when `dir` is empty, `[ -n $x ]` (always true), `for` over `ls`, `local x=$(cmd)` hiding a failure, `chmod 777`, fixed `/tmp` names, `curl \| sh`, `read` without `-r`, unchecked `cd`, `eval`, backticks, `sudo` in scripts. |
| [make](make) | 20 | `cd` on a recipe line of its own (it changes nothing), `rm -rf $(DIR)/*` with `DIR` unset, targets missing from `.PHONY`, `$(eval ...)`, `sudo` in recipes, `curl \| sh`. |
| [structure](structure) | 12 | Any language: module cycles, wide modules, long files, large types; layers each project declares, test code used by shipped code, private modules reached into, helpers written three times, `utils` grab bags, `_old` copies and scratch files. |
| [anti-slop](anti-slop) | 23 | Dillon Mulroy's anti-slop oxlint rules for TypeScript, and its 5 for Effect (off). |

Each language pack also has 11 rules about comments (stamped into a new language's pack by `scripts/comment-rules.ts`): change narration, vague TODOs,
banners, emoji, empty labels, tracker links, commented-out code, comments that restate
the code, legacy scaffolding, AI vocabulary and em dashes (the last two off).

And each has the universal rules its grammar can show, stamped by `scripts/universal-rules.ts`
([RFD0025](../docs/rfds/RFD0025-rules-that-find-bugs.md)): the same code on both sides of an
operator, a name assigned to itself, a condition tested twice in one `if` chain, an assignment
as an `if`'s condition, both branches of an `if` the same, a `;` that ends an `if` or a loop
before its block, a statement after a `return`, a key written twice in one map, a literal
condition (off), invisible Unicode, and keys written into the code.

`semguard rules --packs` lists the packs, and `semguard rules` lists a project's rules with
what each does. Each rule's file says why it exists and where that comes from.

## A pack

```
<pack>/
  pack.toml        summary, languages, sources, which rules warn or are off, and the
                   relations it expects a project to write (`expects = ["structure_layer/2"]`)
  rules/<rule>.dl  a rule, as a project's .semguard/rules/<rule>.dl
  lib/<pack>.dl    the relations its rules share, named after the pack
  fixture/         a project that breaks each rule, and keeps some ways each leaves alone
  expected.txt     every `rule file:line` a check of the fixture finds
```

A rule is an error unless `pack.toml` says it warns (a heuristic, or a direction a
project adopts over time) or is off (one project's taste). `crates/semguard/tests/packs.rs`
checks that each fixture finds exactly `expected.txt`, and that every rule finds
something; `SEMGUARD_BLESS=1 cargo test -p semguard --test packs` rewrites `expected.txt`.
