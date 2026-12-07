#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Runs the benchmark and keeps the log and hyperfine's JSON in the folder named
# by its argument (default results/).
set -euo pipefail
cd "$(dirname "$0")"
out="${1:-results}"
mkdir -p "$out"
docker info --format 'Docker {{.ServerVersion}}, {{.OperatingSystem}}, kernel {{.KernelVersion}}, {{.NCPU}} CPUs, {{.MemTotal}} bytes, {{.Architecture}}' > "$out/machine.txt"
docker run --rm -v /var/run/docker.sock:/var/run/docker.sock -v "$PWD/$out:/r" nb-bench \
  sh -c 'nautra --version; sh /w/bench.sh' 2>&1 | tee "$out/log.txt"
