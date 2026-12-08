#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds each program twice from the same Almide source: as wasm for Nautra and
# as a static Linux binary in a `FROM scratch` image for Docker. Then builds the
# image the benchmark runs in. Needs almide, Docker, and Rust's musl standard
# library for TARGET (rustup target add ...).
#
#   TARGET   aarch64-unknown-linux-musl (default) or x86_64-unknown-linux-musl,
#            matching the machine the benchmark runs on
#   NAUTRA_IMAGE   the image nautra is taken from (default the 0.3.0 release)
#   NAUTRA_BINARY  a Linux nautra binary to use instead, such as a build of a
#                  branch (copied into the image over the one from NAUTRA_IMAGE)
#   PROBE    optional: path to pqc-litmus's api/src/main.almd
set -euo pipefail
cd "$(dirname "$0")"
TARGET="${TARGET:-aarch64-unknown-linux-musl}"
NAUTRA_IMAGE="${NAUTRA_IMAGE:-ghcr.io/aid-on/nautra:0.3.0}"
NAUTRA_BINARY="${NAUTRA_BINARY:-}"
PROBE="${PROBE:-}"
export "CARGO_TARGET_$(echo "$TARGET" | tr 'a-z-' 'A-Z_')_LINKER=rust-lld"
mkdir -p out
for p in hello mix echo hash; do
  almide build "src/$p.almd" --target wasm -o "out/$p.wasm" | tail -1
  almide build "src/$p.almd" --release --target "$TARGET" -o "out/$p.linux" | tail -1
  printf 'FROM scratch\nCOPY out/%s.linux /app\nENTRYPOINT ["/app"]\n' "$p" | docker build -q -f - -t "nb-$p:native" . >/dev/null
done
# echo and hash again as command components, WASI 0.3 and 0.2, for [invoke]:
# the same source, the body on stdin and the answer on stdout.
for p in echo hash; do
  almide build "src/$p.almd" --target wasm --component -o "out/${p}_p2.wasm" | tail -1
  ALMIDE_COMPONENT_P3=1 almide build "src/$p.almd" --target wasm --component --allow-switch ALMIDE_COMPONENT_P3 -o "out/${p}_p3.wasm" | tail -1
done
# The same two programs as wasi:http handlers (WASI 0.3 components), for
# `wasmtime serve` and `nautra run -p`.
for p in web_echo web_hash; do
  almide build "src/$p.almd" --target wasm -o "out/$p.wasm" | tail -1
done
if [ -n "$PROBE" ]; then almide build "$PROBE" --target wasm -o out/probe.wasm | tail -1; fi
cp invoke.toml bench.sh burst.py density.py baselines.sh sweep.py summarize.py post.lua out/
docker build -q --build-arg NAUTRA_IMAGE="$NAUTRA_IMAGE" -t nb-bench . >/dev/null
if [ -n "$NAUTRA_BINARY" ]; then
  cp "$NAUTRA_BINARY" out/nautra
  printf 'FROM nb-bench\nCOPY out/nautra /usr/local/bin/nautra\n' | docker build -q -f - -t nb-bench . >/dev/null
  echo "built nb-bench with $NAUTRA_BINARY"
else
  echo "built nb-bench with $NAUTRA_IMAGE"
fi
