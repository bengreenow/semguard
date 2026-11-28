# RFD0018 - Extraction records what the code is; rules judge it

- Feature Name: `facts_not_verdicts`
- Status: Accepted (by `leostera`, 2026-11-28, "okay let's clean up all of this and enforce a strict boundary")
- Author: `leostera`
- Start Date: `2026-11-28`
- Updated: `2026-11-28`
- Discussion PR: `TBD`
- Tracking Issue: `TBD`

## Summary

anvil's frontends emit facts of a program's structure, names and types, and
nothing else. Every judgement (what's too broad, empty, allowed, generated,
a program's entry point) is a Datalog rule. Each language's `syntax`
relation names constructs (`catch`, `throws`, `if`, `match_arm`) and a new
`syntax_part` relation gives their parts as written; calls say how many
arguments they're given. The verdicts frontends used to emit
(`empty_catch`, `catch_generic`, `wildcard_arm`, `undocumented_unsafe`) are
gone, and a `sites.scm` that judges text no longer compiles.

## Motivation

Until now each language's `syntax` relation mixed what's written (`x!`,
`static mut`) with verdicts the frontend reached on its own:

- Java's `sites.scm` decided which exceptions are broad, that a variable
  named `ignored` excuses an empty `catch`, and what message marks a
  placeholder.
- Go's decided what prints, what exits, and that a file is generated.
- Rust's extractor decided when a `_` arm could have named the variants,
  and how far above an `unsafe` a `SAFETY:` comment may be.

That cost three things. A change of policy was a change of the extractor:
each fix to `no-wildcard-arm` in RFD0017 meant a new summary version and
re-reading every file. A project couldn't make its own call: allowing
`catch (E expected)` in one module, or one more broad exception, meant
Rust code, not a rule. And a pack's rule hid its logic: `no-empty-catch.dl`
was one lookup, its reasoning in a query.

## The boundary

A frontend records:

- the graph: symbols, what contains them, references, imports, types;
- each construct a rule may need, by its kind, with its parts as written:
  their node's kind, their text when on one line, and how many named
  nodes they hold (comments with them, so `{ // why }` holds one);
- calls, by their callee as written and how many arguments they're given.

It never records a judgement: no list of names, no threshold, no
exemption, no "should". Those are `.dl`.

Enforcement:

- A `sites.scm` constrains a tree's shape (node kinds, fields, anchors)
  and never its text: `anvil_lang::constructs::check` refuses one with a
  predicate (`#eq?`, `#match?`, `#any-of?`), and `Queries::new` panics on
  it, so a grammar crate's tests fail.
- Swift and C# run their constructs from a `sites.scm` too, under the same
  check.
- Rust, Python and TypeScript are read with their own parsers (`syn`,
  Ruff's, oxc); their constructs are code, and their kinds are reviewed
  against this RFD. `AGENTS.md` states the rule.

## The facts

```
L:syntax(Site, S, Kind, File, Line)          a construct, in declaration S
L:syntax_part(Site, Role, Node, Text, Children)
L:call(S, Callee, Arguments, File, Line)
```

`Site` is the construct's id (`<file>~s<n>`), as a comment's is
(`<file>~c<n>`). A part's text is empty when it spans lines: a body is
known by its size, not its text.

## Language by language

Each language's pack fixture finds the same violations before and after,
and so does each comparison project.

### Go (fzf: 155 and 155)

| was a site | is |
| --- | --- |
| `generated` | `go:comment` matching Go's header, before the `package` construct |
| `package_main` | `package` with its `name` |
| `panic`, `print`, `exit`, `sleep`, `context_todo` | `go:call` by callee |
| `empty_error_check` | `if` with its `condition` and `body` |
| `empty_interface` | `interface` with its `body`; `type_name` (`any`) |

### Java (Gson: 126 and 126)

| was a site | is |
| --- | --- |
| `main_method` | `method` with its `name` and each `modifier` |
| `print`, `exit`, `sleep` | `java:call` by callee |
| `print_stack_trace` | `java:call` with 0 arguments |
| `empty_catch`, `catch_generic` | `catch` with each `type`, its `name` and `body` |
| `throws_generic` | `throws` with each `type` |
| `override`, `suppress_all` | `annotation` with its `name` and `arguments` |
| `placeholder` | `throw` with its `type` and `message` |
