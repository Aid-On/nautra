#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Not to be merged: builds the next nautra-linux from its source, to check nautra with it.
set -euo pipefail
dir=${1:-.tools/nautra-linux}; mkdir -p "$dir"; dir=$(cd "$dir" && pwd)
scratch=$(mktemp -d)
git clone -q https://github.com/Aid-On/nautra-linux "$scratch/host"
cd "$scratch/host"
git checkout -q 7ea96462c9c4530397cab36200b76929563a01cc
bash scripts/install-almide.sh
.tools/almide/almide build src/main.almd --release -o "$dir/nautra-linux"
"$dir/nautra-linux" --version
