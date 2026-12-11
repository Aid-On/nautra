#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
version=v0.14.0
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=macos-aarch64 sum=092292adfe40beee0111b44f53541b2d2078dfb2432ba033bdfbe123816c125a ;;
  Linux-x86_64) target=linux-x86_64 sum=c4674ab8151dc8b846b016c90f2630f34d217e09aca28be62d9c73541c10523a ;;
  Linux-aarch64) target=linux-aarch64 sum=32853d7651047b1f8653b6ab345ad606f1820594b146dd709d325f279aab52d4 ;;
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
