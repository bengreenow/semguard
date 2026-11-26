# Swift rules

Rules for the slop agents leave in Swift, to copy into a project's
`.anvil/rules` ([RFD0009](../../docs/rfds/RFD0009-swift-and-csharp.md)).
Each reads one file's syntax, so it's checked one file at a time and
only files that changed are checked again.

| rule | what it finds |
| --- | --- |
| `no-force` | `x!`, `try!` and `as!` outside `Tests/` |
| `no-print` | `print`, `debugPrint`, `dump` and `NSLog` outside `Tests/` |
| `no-swallowed-errors` | an empty `catch` |
| `function-size` | a function over 80 lines, or nested over 4 deep, outside `Tests/` |
| `comment-vague-todo`, `comment-change-narration`, `comment-legacy` | anvil's own comment rules, on `swift:comment` |

What they find, as of 2026-11-26:

| project | files | no-force | no-print | no-swallowed-errors | function-size | comments |
| --- | --- | --- | --- | --- | --- | --- |
| Alamofire | 101 | 22 | 2 | 9 | 7 | 3 |
| swift-nio | 558 | 838 | 160 | 33 | 116 | 67 |
