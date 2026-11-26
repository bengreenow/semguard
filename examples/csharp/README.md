# C# rules

Rules for the slop agents leave in C#, to copy into a project's
`.anvil/rules` ([RFD0009](../../docs/rfds/RFD0009-swift-and-csharp.md)).
All but `no-console` read one file's syntax, so each is checked one file
at a time. `no-console` reads the project's references: `Console.WriteLine`
is a call of something outside the project.

| rule | what it finds |
| --- | --- |
| `no-async-void` | `async void` that isn't an event handler |
| `no-sync-over-async` | `.Result`, `.Wait()` and `.GetResult()` on a task |
| `no-swallowed-exceptions` | an empty `catch` |
| `no-warning-pragmas` | `#pragma warning disable` and `#nullable disable` |
| `no-console` | a call of `Console.*` outside `Program.cs` |
| `function-size` | a function over 80 lines, or nested over 4 deep, outside tests |
| `comment-vague-todo`, `comment-change-narration`, `comment-legacy` | anvil's own comment rules, on `cs:comment` |

What they find, as of 2026-11-26:

| project | files | async void | sync over async | swallowed | pragmas | console | function-size | comments |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| jellyfin | 2,292 | 18 | 72 | 70 | 1,031 | 4 | 419 | 140 |
| Newtonsoft.Json | 951 | 0 | 5 | 9 | 166 | 276 | 135 | 11 |
