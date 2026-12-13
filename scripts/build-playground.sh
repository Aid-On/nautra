#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds the playground (playground/) into the site, at /playground/: nautra's
# own reading of a line and its exit (src/playground.almd), and the workload,
# each as Wasm with the JavaScript that loads it.
#
#   bash scripts/build-playground.sh [OUT]      OUT defaults to site/public/playground
set -euo pipefail
cd "$(dirname "$0")/.."
almide="$PWD/${ALMIDE:-.tools/almide/almide}"
out="${1:-site/public/playground}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
"$almide" build src/playground.almd --target wasm --host js -o "$out/policy.wasm"
(cd playground/agent && "$almide" build agent.almd --target wasm --host js -o "$out/agent.wasm")
cp playground/index.html playground/worker.js playground/nautra.mjs playground/proxy.mjs "$out/"
(cd kernel && "$almide" build src/main.almd --target wasm --allow-incomplete-verification -o "$out/kernel.wasm")
rootfs=alpine-minirootfs-3.22.8-aarch64.tar.gz
curl -fsSL "https://dl-cdn.alpinelinux.org/alpine/v3.22/releases/aarch64/$rootfs" -o "$out/alpine.tar.gz"
echo "$(cat playground/alpine.sha256)  $out/alpine.tar.gz" | sha256sum -c -
rm -f "$out"/*.d.ts
