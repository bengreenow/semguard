#!/usr/bin/env bash
set -euo pipefail

# Build all semguard playground WASM bundles for sites/semguard.leostera.dev/public/wasm/.
# Uses rustup's wasm32-wasip1 target and zig cc -target wasm32-wasi for tree-sitter C/C++ grammars.

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
OUT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)/public/wasm"
mkdir -p "$OUT_DIR"

RUSTUP_BIN="$(dirname "$(rustup which rustc)")"
export PATH="$RUSTUP_BIN:$PATH"

WRAP_DIR="$(mktemp -d)"
trap 'rm -rf "$WRAP_DIR"' EXIT

cat > "$WRAP_DIR/zig-cc-wasi" <<'EOF'
#!/bin/sh
args=""
for a in "$@"; do
  case "$a" in
    --target=*|-D_DARWIN_C_SOURCE) ;;
    *) args="$args \"$a\"" ;;
  esac
done
eval exec zig cc -target wasm32-wasi $args
EOF
cat > "$WRAP_DIR/zig-cxx-wasi" <<'EOF'
#!/bin/sh
args=""
for a in "$@"; do
  case "$a" in
    --target=*|-D_DARWIN_C_SOURCE) ;;
    *) args="$args \"$a\"" ;;
  esac
done
eval exec zig c++ -target wasm32-wasi $args
EOF
chmod +x "$WRAP_DIR/zig-cc-wasi" "$WRAP_DIR/zig-cxx-wasi"

export CC_wasm32_wasip1="$WRAP_DIR/zig-cc-wasi"
export CXX_wasm32_wasip1="$WRAP_DIR/zig-cxx-wasi"
export AR_wasm32_wasip1="/opt/homebrew/opt/llvm/bin/llvm-ar"

ONLY="${1:-all}"
LLVM_STRIP="${LLVM_STRIP:-/opt/homebrew/opt/llvm/bin/llvm-strip}"

build_bundle() {
  local name="$1"
  local features="$2"
  if [[ "$ONLY" != "all" && "$ONLY" != "$name" ]]; then
    return 0
  fi
  echo "==> Building $name ($features)"
  (
    cd "$SCRIPT_DIR"
    cargo build --target wasm32-wasip1 --release --no-default-features --features "$features"
  )
  local tmp="$OUT_DIR/$name.wasm"
  cp "$SCRIPT_DIR/target/wasm32-wasip1/release/semguard_wasm.wasm" "$tmp"
  if [[ -x "$LLVM_STRIP" ]]; then
    "$LLVM_STRIP" "$tmp"
  fi
  gzip -9 -f "$tmp"
  local gz
  gz=$(wc -c < "$OUT_DIR/$name.wasm.gz" | tr -d ' ')
  printf "    %s.wasm.gz: %.2f MiB\n" "$name" "$(echo "$gz / 1048576" | bc -l)"
}

build_bundle "core" "lang-spock,lang-datalog,lang-verse,lang-carbon,lang-crystal,lang-pony,lang-wasm"
build_bundle "systems" "lang-c,lang-cpp,lang-go,lang-java,lang-kotlin,lang-zig,lang-odin,lang-proto,lang-toml,lang-yaml,lang-json"
build_bundle "native" "lang-asm,lang-d,lang-fortran,lang-objc,lang-make"
build_bundle "polyglot" "lang-clojure,lang-dart,lang-fsharp,lang-mojo,lang-perl"
build_bundle "scripting" "lang-gdscript,lang-php,lang-ruby,lang-bash,lang-zsh,lang-lua,lang-julia,lang-nix"
build_bundle "functional" "lang-ocaml,lang-erlang,lang-elixir,lang-haskell,lang-gleam,lang-rescript,lang-prolog"
build_bundle "sql" "lang-sql"
build_bundle "lean" "lang-lean"
