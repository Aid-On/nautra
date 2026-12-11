#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
version=v0.12.1
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=macos-aarch64 sum=b20b997bcd577b064147dc8cba31516198402fed2227f74e1510e79c54ef685b ;;
  Linux-x86_64) target=linux-x86_64 sum=7206800f2f83bb3251a133dbc9d565a921c3eb484a64404d06c939d2188ef394 ;;
  Linux-aarch64) target=linux-aarch64 sum=0ee55b82e5b0fe45897b5422f96647cad25ddd924e827d788d562529c68297ed ;;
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
