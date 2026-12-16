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
cp playground/index.html playground/nautra.mjs playground/proxy.mjs playground/sealed.mjs playground/nautra.png playground/favicon.png playground/nautra-jp.woff2 playground/nautra-font-OFL.txt "$out/"
(cd kernel && "$almide" build src/main.almd --target wasm --allow-incomplete-verification -o "$out/kernel.wasm")
token=$(curl -fsSL "https://auth.docker.io/token?service=registry.docker.io&scope=repository:library/python:pull" | python3 -c 'import json, sys; print(json.load(sys.stdin)["token"])')
n=0
while read -r digest; do
  curl -fsSL -H "Authorization: Bearer $token" "https://registry-1.docker.io/v2/library/python/blobs/$digest" -o "$out/layer$n.tar.gz"
  echo "${digest#sha256:}  $out/layer$n.tar.gz" | sha256sum -c -
  n=$((n + 1))
done < playground/layers.txt
rm -f "$out"/*.d.ts
