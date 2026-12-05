// Generated from bench/results/2026-12-02*-v010-*.json, 2026-12-03-wave12-mac-studio.json,
// 2026-12-03-wave3-mac-studio.json, 2026-12-03-last5-mac-studio.json, and 2026-12-03-spock-mojo-mac-studio.json.
// Apple M1 Ultra, seven warm single-edit runs. Rust and Swift use the defect report for the named project.
export interface WaveBenchRow {
  id: string;
  language: string;
  repo: string;
  repoFull: string;
  files?: number;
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
    "id": "mojo",
    "language": "Mojo",
    "repo": "modular",
    "repoFull": "modular/modular",
    "files": 21,
    "loc": 1960,
    "tool": "mojo build",
    "toolMs": 756.57,
    "sgMs": 11.41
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
    "sgMs": 13.06
  },
  {
    "id": "clojure",
    "language": "Clojure",
    "repo": "babashka",
    "repoFull": "babashka/babashka",
    "files": 72,
    "loc": 12761,
    "tool": "clj-kondo",
    "toolMs": 420.44,
    "sgMs": 13.52
  },
  {
    "id": "lean",
    "language": "Lean",
    "repo": "lean4",
    "repoFull": "leanprover/lean4",
    "files": 33,
    "loc": 8803,
    "tool": "lean",
    "toolMs": 1293.69,
    "sgMs": 43.09
  },
  {
    "id": "yaml",
    "language": "YAML",
    "repo": "examples",
    "repoFull": "kubernetes/examples",
    "files": 250,
    "loc": 7196,
    "tool": "yamllint",
    "toolMs": 571.09,
    "sgMs": 19.52
  },
  {
    "id": "erlang",
    "language": "Erlang",
    "repo": "cowboy",
    "repoFull": "ninenines/cowboy",
    "files": 29,
    "loc": 13025,
    "tool": "erlc",
    "toolMs": 416.7,
    "sgMs": 16.34
  },
  {
    "id": "typescript",
    "language": "TypeScript",
    "repo": "zod",
    "repoFull": "colinhacks/zod",
    "files": 333,
    "loc": 90382,
    "tool": "Biome",
    "toolMs": 154.15,
    "sgMs": 9.49
  },
  {
    "id": "gleam",
    "language": "Gleam",
    "repo": "stdlib",
    "repoFull": "gleam-lang/stdlib",
    "files": 42,
    "loc": 19594,
    "tool": "gleam check",
    "toolMs": 270.14,
    "sgMs": 14.91
  },
  {
    "id": "rust",
    "language": "Rust",
    "repo": "ripgrep",
    "repoFull": "BurntSushi/ripgrep",
    "loc": 58485,
    "tool": "clippy",
    "toolMs": 638.5222085,
    "sgMs": 55.6008125
  },
  {
    "id": "datalog",
    "language": "Datalog",
    "repo": "souffle",
    "repoFull": "souffle-lang/souffle",
    "files": 121,
    "loc": 10244,
    "tool": "souffle",
    "toolMs": 232.6,
    "sgMs": 15.37
  },
  {
    "id": "ocaml",
    "language": "OCaml",
    "repo": "dune",
    "repoFull": "ocaml/dune",
    "files": 1041,
    "loc": 150260,
    "tool": "ocamlc",
    "toolMs": 827.26,
    "sgMs": 55.54
  },
  {
    "id": "proto",
    "language": "Protobuf",
    "repo": "data-plane-api",
    "repoFull": "envoyproxy/data-plane-api",
    "files": 677,
    "loc": 73694,
    "tool": "buf lint",
    "toolMs": 503.16,
    "sgMs": 41.9
  },
  {
    "id": "cpp",
    "language": "C++",
    "repo": "leveldb",
    "repoFull": "google/leveldb",
    "files": 43,
    "loc": 13542,
    "tool": "Cppcheck",
    "toolMs": 207.54,
    "sgMs": 17.29
  },
  {
    "id": "julia",
    "language": "Julia",
    "repo": "JSON.jl",
    "repoFull": "JuliaIO/JSON.jl",
    "files": 6,
    "loc": 4335,
    "tool": "julia",
    "toolMs": 121.08,
    "sgMs": 11.67
  },
  {
    "id": "rescript",
    "language": "ReScript",
    "repo": "rescript-core",
    "repoFull": "rescript-lang/rescript-core",
    "files": 80,
    "loc": 15480,
    "tool": "rescript",
    "toolMs": 124.78,
    "sgMs": 18.42
  },
  {
    "id": "crystal",
    "language": "Crystal",
    "repo": "crystal",
    "repoFull": "crystal-lang/crystal",
    "files": 190,
    "loc": 91947,
    "tool": "crystal",
    "toolMs": 173.67,
    "sgMs": 27.12
  },
  {
    "id": "asm",
    "language": "Assembly",
    "repo": "dav1d",
    "repoFull": "videolan/dav1d",
    "files": 23,
    "loc": 41448,
    "tool": "clang -x asm",
    "toolMs": 105.43,
    "sgMs": 19
  },
  {
    "id": "json",
    "language": "JSON",
    "repo": "JSON-Schema-Test-Suite",
    "repoFull": "json-schema-org/JSON-Schema-Test-Suite",
    "files": 88,
    "loc": 26143,
    "tool": "Biome",
    "toolMs": 95,
    "sgMs": 24.25
  },
  {
    "id": "toml",
    "language": "TOML",
    "repo": "cargo",
    "repoFull": "rust-lang/cargo",
    "files": 680,
    "loc": 8631,
    "tool": "taplo",
    "toolMs": 115.78,
    "sgMs": 31.21
  },
  {
    "id": "swift",
    "language": "Swift",
    "repo": "swift-nio",
    "repoFull": "apple/swift-nio",
    "loc": 211110,
    "tool": "SwiftLint",
    "toolMs": 189.043375,
    "sgMs": 52.915959
  },
  {
    "id": "wasm",
    "language": "WebAssembly",
    "repo": "wasm-tools",
    "repoFull": "bytecodealliance/wasm-tools",
    "files": 159,
    "loc": 2513,
    "tool": "wasm-tools",
    "toolMs": 159.8,
    "sgMs": 49.13
  },
  {
    "id": "spock",
    "language": "Spock",
    "repo": "spock",
    "repoFull": "leostera/spock",
    "files": 88,
    "loc": 13248,
    "tool": "spock test",
    "toolMs": 37.86,
    "sgMs": 12.24
  },
  {
    "id": "fortran",
    "language": "Fortran",
    "repo": "stdlib",
    "repoFull": "fortran-lang/stdlib",
    "files": 22,
    "loc": 10109,
    "tool": "Fortitude",
    "toolMs": 42.21,
    "sgMs": 13.7
  },
  {
    "id": "lua",
    "language": "Lua",
    "repo": "kong",
    "repoFull": "Kong/kong",
    "files": 606,
    "loc": 114075,
    "tool": "Selene",
    "toolMs": 100.54,
    "sgMs": 34.13
  },
  {
    "id": "d",
    "language": "D",
    "repo": "phobos",
    "repoFull": "dlang/phobos",
    "files": 8,
    "loc": 26891,
    "tool": "ldc2",
    "toolMs": 80.13,
    "sgMs": 29.24
  },
  {
    "id": "odin",
    "language": "Odin",
    "repo": "Odin",
    "repoFull": "odin-lang/Odin",
    "files": 8,
    "loc": 5312,
    "tool": "odin check",
    "toolMs": 52.23,
    "sgMs": 21.99
  },
  {
    "id": "prolog",
    "language": "Prolog",
    "repo": "swipl-devel",
    "repoFull": "SWI-Prolog/swipl-devel",
    "files": 209,
    "loc": 104578,
    "tool": "swipl",
    "toolMs": 112.75,
    "sgMs": 61.09
  },
  {
    "id": "python",
    "language": "Python",
    "repo": "httpx",
    "repoFull": "encode/httpx",
    "files": 23,
    "loc": 8827,
    "tool": "Ruff",
    "toolMs": 14.83,
    "sgMs": 9.82
  },
  {
    "id": "zsh",
    "language": "Zsh",
    "repo": "ohmyzsh",
    "repoFull": "ohmyzsh/ohmyzsh",
    "files": 381,
    "loc": 36217,
    "tool": "zsh -n",
    "toolMs": 41.87,
    "sgMs": 28.06
  },
  {
    "id": "make",
    "language": "Makefile",
    "repo": "git",
    "repoFull": "git/git",
    "files": 20,
    "loc": 5975,
    "tool": "checkmake",
    "toolMs": 56.28,
    "sgMs": 38.3
  },
  {
    "id": "nix",
    "language": "Nix",
    "repo": "home-manager",
    "repoFull": "nix-community/home-manager",
    "files": 1414,
    "loc": 128853,
    "tool": "statix",
    "toolMs": 66.98,
    "sgMs": 70.65
  },
  {
    "id": "zig",
    "language": "Zig",
    "repo": "ghostty",
    "repoFull": "ghostty-org/ghostty",
    "files": 632,
    "loc": 392762,
    "tool": "zlint",
    "toolMs": 71.56,
    "sgMs": 83.71
  }
];

export const WAVE_BENCH_BY_ID: Record<string, WaveBenchRow> = Object.fromEntries(WAVE_BENCHMARKS.map((r) => [r.id, r]));
