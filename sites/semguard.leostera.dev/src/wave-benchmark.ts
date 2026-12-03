// Generated from bench/results/2026-12-02*-v010-*.json, 2026-12-03-wave12-mac-studio.json,
// 2026-12-03-wave3-mac-studio.json, and 2026-12-03-last5-mac-studio.json, 2026-12-03-spock-mojo-mac-studio.json (Apple M1 Ultra, 7 warm single-edit runs).
export interface WaveBenchRow {
  id: string;
  language: string;
  repo: string;
  repoFull: string;
  files: number;
  loc: number;
  tool: string;
  toolMs: number;
  sgMs: number;
}

export const WAVE_BENCHMARKS: WaveBenchRow[] = [
  {
    "id": "objc",
    "language": "Objective-C",
    "repo": "SDWebImage",
    "repoFull": "SDWebImage/SDWebImage",
    "files": 120,
    "loc": 22523,
    "tool": "clang",
    "toolMs": 3680.59,
    "sgMs": 7.36
  },
  {
    "id": "pony",
    "language": "Pony",
    "repo": "ponyc",
    "repoFull": "ponylang/ponyc",
    "files": 24,
    "loc": 8434,
    "tool": "ponyc",
    "toolMs": 2928.42,
    "sgMs": 12.48
  },
  {
    "id": "haskell",
    "language": "Haskell",
    "repo": "aeson",
    "repoFull": "haskell/aeson",
    "files": 32,
    "loc": 14496,
    "tool": "HLint",
    "toolMs": 3819.53,
    "sgMs": 17.59
  },
  {
    "id": "c",
    "language": "C",
    "repo": "jq",
    "repoFull": "jqlang/jq",
    "files": 44,
    "loc": 27298,
    "tool": "Cppcheck",
    "toolMs": 10119.62,
    "sgMs": 46.64
  },
  {
    "id": "go",
    "language": "Go",
    "repo": "gin",
    "repoFull": "gin-gonic/gin",
    "files": 99,
    "loc": 24556,
    "tool": "golangci-lint",
    "toolMs": 3981.14,
    "sgMs": 20.21
  },
  {
    "id": "kotlin",
    "language": "Kotlin",
    "repo": "okhttp",
    "repoFull": "square/okhttp",
    "files": 343,
    "loc": 106109,
    "tool": "detekt",
    "toolMs": 8000.2,
    "sgMs": 45.48
  },
  {
    "id": "fsharp",
    "language": "F#",
    "repo": "Argu",
    "repoFull": "fsprojects/Argu",
    "files": 13,
    "loc": 3672,
    "tool": "dotnet build",
    "toolMs": 2495.61,
    "sgMs": 17.28
  },
  {
    "id": "java",
    "language": "Java",
    "repo": "gson",
    "repoFull": "google/gson",
    "files": 87,
    "loc": 20161,
    "tool": "Checkstyle",
    "toolMs": 2282.28,
    "sgMs": 16.17
  },
  {
    "id": "gdscript",
    "language": "GDScript",
    "repo": "godot-demo-projects",
    "repoFull": "godotengine/godot-demo-projects",
    "files": 462,
    "loc": 30505,
    "tool": "gdlint",
    "toolMs": 3067.42,
    "sgMs": 30.6
  },
  {
    "id": "php",
    "language": "PHP",
    "repo": "guzzle",
    "repoFull": "guzzle/guzzle",
    "files": 76,
    "loc": 22337,
    "tool": "PHPStan",
    "toolMs": 2013.14,
    "sgMs": 22.21
  },
  {
    "id": "ruby",
    "language": "Ruby",
    "repo": "sidekiq",
    "repoFull": "sidekiq/sidekiq",
    "files": 69,
    "loc": 10881,
    "tool": "RuboCop",
    "toolMs": 941.29,
    "sgMs": 15.21
  },
  {
    "id": "elixir",
    "language": "Elixir",
    "repo": "credo",
    "repoFull": "rrrene/credo",
    "files": 278,
    "loc": 30714,
    "tool": "Credo",
    "toolMs": 1204.25,
    "sgMs": 19.82
  },
  {
    "id": "perl",
    "language": "Perl",
    "repo": "mojo",
    "repoFull": "mojolicious/mojo",
    "files": 112,
    "loc": 35583,
    "tool": "perl -c",
    "toolMs": 1124.74,
    "sgMs": 18.98
  },
  {
    "id": "bash",
    "language": "Bash",
    "repo": "bash-it",
    "repoFull": "Bash-it/bash-it",
    "files": 11,
    "loc": 2551,
    "tool": "ShellCheck",
    "toolMs": 880.84,
    "sgMs": 15.15
  },
  {
    "id": "csharp",
    "language": "C#",
    "repo": "serilog",
    "repoFull": "serilog/serilog",
    "files": 113,
    "loc": 14143,
    "tool": "Roslyn",
    "toolMs": 769.57,
    "sgMs": 16.82
  },
  {
    "id": "dart",
    "language": "Dart",
    "repo": "http",
    "repoFull": "dart-lang/http",
    "files": 48,
    "loc": 5759,
    "tool": "dart analyze",
    "toolMs": 484.29,
    "sgMs": 11.72
  },
  {
    "id": "sql",
    "language": "SQL",
    "repo": "auth",
    "repoFull": "supabase/auth",
    "files": 78,
    "loc": 1411,
    "tool": "SQLFluff",
    "toolMs": 520.8,

[325 more lines in file. Use offset=201 to continue.]