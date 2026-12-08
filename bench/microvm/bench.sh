#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Records what was measured on and runs the measurement.
#
#   bash bench.sh RESULTS_DIR [REPS]     (REPS: 12 unless given)
#
# Needs out/ from build.sh and build-kernel.sh, and /dev/kvm.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
results="$1"
reps="${2:-12}"
mkdir -p "$results"
{
  echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "host kernel: $(uname -r)"
  grep -m1 "model name" /proc/cpuinfo
  echo "cpus: $(nproc)"
  grep MemTotal /proc/meminfo
  . /etc/os-release && echo "os: $PRETTY_NAME"
  qemu-system-x86_64 --version | head -1
  echo "nautra: $("$here/out/nautra" version)"
  echo "nautra binary: $(wc -c < "$here/out/nautra") bytes, sha256 $(sha256sum "$here/out/nautra" | cut -d' ' -f1)"
  "$here/../../.tools/almide/almide" --version | sed 's/^/almide: /'
  rustc --version 2>/dev/null | sed 's/^/rustc: /' || true
  echo "distro guest kernel: $(file -b "$here/out/vmlinuz-distro" | grep -o 'version [^ ]*')"
  echo "small guest kernel: $(cat "$here/out/bzImage-small.version") from $(ls /usr/src/linux-source-*.tar.bz2 | sort -V | tail -1), config in out/config-small"
  for f in vmlinuz-distro vmlinux-small bzImage-small initramfs-nautra.cpio initramfs-plain.cpio nautra plain-init echo echo.wasm; do
    printf '%-22s %10d bytes, gzip -9: %d bytes\n' "$f" "$(wc -c < "$here/out/$f")" "$(gzip -9c "$here/out/$f" | wc -c)"
  done
} > "$results/machine.txt"
cat "$results/machine.txt"
cp "$here/out/config-small" "$results/config-small"
python3 "$here/run.py" "$results" "$reps" | tee "$results/log.txt"
python3 "$here/summarize.py" "$results" | tee "$results/summary.md"
