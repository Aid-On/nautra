#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Not to be merged: builds the next nautra-linux from its source, to check nautra with it.
set -euo pipefail
dir=${1:-.tools/nautra-linux}; mkdir -p "$dir"; dir=$(cd "$dir" && pwd)
scratch=$(mktemp -d)
git clone -q https://github.com/Aid-On/nautra-linux "$scratch/host"
cd "$scratch/host"
git checkout -q 33fc5be817d9c3ff1864d3e39c17642890394bd6
bash scripts/install-almide.sh
.tools/almide/almide build src/main.almd --release -o "$dir/nautra-linux"
"$dir/nautra-linux" --version
