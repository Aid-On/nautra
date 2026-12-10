#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
version=v0.11.3
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin sum=850399eea27d29a188e13d027f6883009250238d67b8ecb55eb6323dcfc35625 ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu sum=d7c2967ae114e2fe6409562bf7c73c6daca8336d8eea9d421574138c08f6672d ;;
  Linux-aarch64) target=aarch64-unknown-linux-gnu sum=5e26c3ee45ee24af792f8f010df24fc6bc28d3e310b1d1f31dce1b1e4b295a8b ;;
  *) echo "no unkernel-rs binary for $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac
dir=${1:-.tools/unkernel-rs}; mkdir -p "$dir"
scratch=$(mktemp -d); trap 'rm -rf "$scratch"' EXIT
name=unkernel-rs-$version-$target
curl -fsSL "https://github.com/NJannasch/unkernel-rs/releases/download/$version/$name.tar.gz" -o "$scratch/a.tar.gz"
python3 - "$scratch/a.tar.gz" "$sum" <<'PY'
import hashlib, sys
got = hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest()
sys.exit(None if got == sys.argv[2] else f"unkernel-rs checksum mismatch: {got}")
PY
tar -xzf "$scratch/a.tar.gz" -C "$scratch"
cp "$(find "$scratch" -name unkernel-rs -type f)" "$dir/unkernel-rs"
"$dir/unkernel-rs" --version
