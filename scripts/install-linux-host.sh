#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
version=v0.12.0
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=macos-aarch64 sum=d66ad7b9cc5292d5817130d93114be5f2757a1e99ded3c1bc2d902f220ce3378 ;;
  Linux-x86_64) target=linux-x86_64 sum=fd6c725b8467c9abf821ba6d6cc7c34888e6572e4d1fa45e85c6d3c6dd73a14f ;;
  Linux-aarch64) target=linux-aarch64 sum=cea5728de48202c3dceed44063478b33941fa454ab070634d2374f5ecf17b5ed ;;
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
