#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Not to be merged: builds the next nautra-linux from its source, to check nautra with it.
set -euo pipefail
dir=${1:-.tools/nautra-linux}; mkdir -p "$dir"; dir=$(cd "$dir" && pwd)
scratch=$(mktemp -d)
git clone -q https://github.com/Aid-On/nautra-linux "$scratch/host"
cd "$scratch/host"
git checkout -q de2eb4680c5d4de73f8e996313bc81f4aa0a43a8
bash scripts/install-almide.sh
.tools/almide/almide build src/main.almd --release -o "$dir/nautra-linux"
"$dir/nautra-linux" --version
