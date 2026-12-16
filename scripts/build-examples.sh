#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds the examples.
#
#   bash scripts/build-examples.sh            the Almide guests, to target/wasm/<name>.wasm
#   bash scripts/build-examples.sh go rust    the examples in those languages,
#                                             to target/wasm/<language>/<name>.wasm
#
# The Almide guests are what the integration suite runs, and need only the
# pinned compiler. A language that is named is built with its own toolchain,
# and it is an error if that is missing: Go 1.21 or newer, or cargo with the
# wasm32-wasip2 target (`rustup target add wasm32-wasip2`). The Rust examples
# over a C or C++ library (sqlite, duckdb) are built as well when
# WASI_SDK_PATH names an unpacked wasi-sdk, and left out when it does not.
set -euo pipefail
cd "$(dirname "$0")/.."

almide_guests() {
  local almide="${ALMIDE:-.tools/almide/almide}" source name
  mkdir -p target/wasm
  for source in examples/*/*.almd; do
    name="$(basename "$source" .almd)"
    "$almide" build "$source" --target wasm -o "target/wasm/$name.wasm" 2>&1 | grep -E "^Built|error" || true
  done
  # The same program as a WASI 0.2 component, to cover that path too.
  "$almide" build examples/motd/motd.almd --target wasm --component -o target/wasm/motd.component.wasm 2>&1 | grep -E "^Built|error" || true
  "$almide" build examples/draw/draw.almd --target wasm --component -o target/wasm/draw.component.wasm 2>&1 | grep -E "^Built|error" || true
  ALMIDE_COMPONENT_P3=1 "$almide" build examples/draw/draw.almd --target wasm --component --allow-switch ALMIDE_COMPONENT_P3 -o target/wasm/draw.p3.wasm 2>&1 | grep -E "^Built|error" || true
  # Components for [invoke]: count as WASI 0.2 and 0.3, and the CGI guest as
  # WASI 0.3 (a direct WASI 0.2 build has no environment variables).
  "$almide" build examples/count/count.almd --target wasm --component -o target/wasm/count.component.wasm 2>&1 | grep -E "^Built|error" || true
  ALMIDE_COMPONENT_P3=1 "$almide" build examples/count/count.almd --target wasm --component --allow-switch ALMIDE_COMPONENT_P3 -o target/wasm/count.p3.wasm 2>&1 | grep -E "^Built|error" || true
  ALMIDE_COMPONENT_P3=1 "$almide" build examples/cgi/cgi.almd --target wasm --component --allow-switch ALMIDE_COMPONENT_P3 -o target/wasm/cgi.p3.wasm 2>&1 | grep -E "^Built|error" || true
}

# One module for each directory; a module with cmd/ builds one program for
# each directory under it.
go_examples() {
  command -v go >/dev/null || { echo "build-examples: go is not on PATH" >&2; exit 1; }
  local out="$PWD/target/wasm/go" module dir program name
  mkdir -p "$out"
  for module in examples/go/*/go.mod; do
    dir="$(dirname "$module")"
    if [ -d "$dir/cmd" ]; then
      for program in "$dir"/cmd/*/; do
        name="$(basename "$program")"
        (cd "$dir" && GOOS=wasip1 GOARCH=wasm go build -o "$out/$name.wasm" "./cmd/$name")
        echo "Built target/wasm/go/$name.wasm"
      done
    else
      name="$(basename "$dir")"
      (cd "$dir" && GOOS=wasip1 GOARCH=wasm go build -o "$out/$name.wasm" .)
      echo "Built target/wasm/go/$name.wasm"
    fi
  done
}

# One crate for each directory, built as a WASI 0.2 component from the
# versions its Cargo.lock names. cargo is run from the crate's directory, so
# that a .cargo/config.toml there is read. A crate whose Cargo.toml says
# `wasi-sdk = true` compiles C or C++, and is left out unless WASI_SDK_PATH
# names a wasi-sdk.
rust_examples() {
  command -v cargo >/dev/null || { echo "build-examples: cargo is not on PATH" >&2; exit 1; }
  local built="$PWD/target/rust-examples" manifest dir name file
  mkdir -p target/wasm/rust
  for manifest in examples/rust/*/Cargo.toml; do
    dir="$(dirname "$manifest")"
    name="$(basename "$dir")"
    if grep -q '^wasi-sdk = true' "$manifest"; then
      if [ -z "${WASI_SDK_PATH:-}" ]; then
        echo "Left out $dir: it compiles C or C++, and WASI_SDK_PATH names no wasi-sdk"
        continue
      fi
      [ -x "$WASI_SDK_PATH/bin/clang" ] || { echo "build-examples: WASI_SDK_PATH is '$WASI_SDK_PATH', and there is no bin/clang in it" >&2; exit 1; }
    fi
    (cd "$dir" && cargo build --quiet --release --locked --target wasm32-wasip2 --target-dir "$built")
    # cargo names a library's file with _ where the crate has -.
    file="$built/wasm32-wasip2/release/$name.wasm"
    [ -f "$file" ] || file="$built/wasm32-wasip2/release/${name//-/_}.wasm"
    cp "$file" "target/wasm/rust/$name.wasm"
    echo "Built target/wasm/rust/$name.wasm"
  done
}

if [ "$#" -eq 0 ]; then
  almide_guests
fi
for language in "$@"; do
  case "$language" in
    almide) almide_guests ;;
    go) go_examples ;;
    rust) rust_examples ;;
    *) echo "build-examples: '$language' is not a language there are examples in: almide, go, rust" >&2; exit 2 ;;
  esac
done
