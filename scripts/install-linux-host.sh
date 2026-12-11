#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
version=v0.13.0
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=macos-aarch64 sum=f3de47b6aaf64122c5df3b626196258738110b01566fc6d124b5df9174a105c0 ;;
  Linux-x86_64) target=linux-x86_64 sum=aba4a96b27ee73414f7ea4bd486ef6dfc10d593c07133c679e24a06be9a9bfb9 ;;
  Linux-aarch64) target=linux-aarch64 sum=7b451e0203f87ecdd3b9e8bc3d5ae5b316d37a42e2e3c480f7fbbeb96c45f917 ;;
  *) echo "no nautra-linux binary for $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac
dir=${1:-.tools/nautra-linux}; mkdir -p "$dir"
scratch=$(mktemp -d); trap 'rm -rf "$scratch"' EXIT
name=nautra-linux-$version-$target
curl -fsSL "https://github.com/Aid-On/nautra-linux/releases/download/$version/$name.tar.gz" -o "$scratch/a.tar.gz"
python3 - "$scratch/a.tar.gz" "$sum" <<'PY'
import hashlib, sys
got = hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest()
sys.exit(None if got == sys.argv[2] else f"nautra-linux checksum mismatch: {got}")
PY
tar -xzf "$scratch/a.tar.gz" -C "$scratch"
cp "$(find "$scratch" -name nautra-linux -type f)" "$dir/nautra-linux"
"$dir/nautra-linux" --version
