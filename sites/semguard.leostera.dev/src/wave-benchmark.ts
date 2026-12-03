// Generated from bench/results/2026-12-03-wave12-mac-studio.json (Apple M1 Ultra, 7 interleaved warm single-edit runs).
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
    "id": "zig",
    "language": "Zig",
    "repo": "ghostty",
    "repoFull": "ghostty-org/ghostty",
    "files": 632,
    "loc": 392762,
    "tool": "zlint",
    "toolMs": 71.56,
    "sgMs": 83.71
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
    "id": "nix",
    "language": "Nix",
    "repo": "home-manager",
    "repoFull": "nix-community/home-manager",
    "files": 1414,
    "loc": 128853,
    "tool": "statix",
    "toolMs": 66.98,
    "sgMs": 70.65
  }
];

export const WAVE_BENCH_BY_ID: Record<string, WaveBenchRow> = Object.fromEntries(WAVE_BENCHMARKS.map((r) => [r.id, r]));
