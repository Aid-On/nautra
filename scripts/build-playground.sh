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
cp playground/index.html playground/worker.js playground/linux.mjs playground/vsock.mjs playground/proxy.mjs "$out/"
rm -f "$out"/*.d.ts
