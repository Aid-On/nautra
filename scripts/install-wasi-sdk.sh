#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Installs wasi-sdk, the C and C++ compiler for WASI that two of the examples
# are built with (examples/rust/sqlite, examples/rust/duckdb), and prints
# where it is.
#
#   export WASI_SDK_PATH="$(bash scripts/install-wasi-sdk.sh)"
#   bash scripts/build-examples.sh rust
#
# The release is pinned, and each archive is checked against the checksum
# written here before it is unpacked. Nothing else in the repository needs
# it.
set -euo pipefail
version="34.0"
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=x86_64-linux; sum=b761e3a0721dbae9c09a0059e5fdb2bf917d1b4a8a7b430fb3b5aafb0984b2c4 ;;
  Linux-aarch64|Linux-arm64) platform=arm64-linux; sum=f7e243dff54d60bcc576e94d6166b69f410f2500ae4a9ceef34315be10e77971 ;;
  Darwin-arm64) platform=arm64-macos; sum=9c59398106b417f8f14913380fdf0097a8cc0ff4af9eb3ce0065a859e88d49e9 ;;
  *) echo "install-wasi-sdk: no pinned wasi-sdk for $(uname -s) on $(uname -m)" >&2; exit 1 ;;
esac
name="wasi-sdk-${version}-${platform}"
install_dir="${1:-.tools/wasi-sdk}"
if [ ! -x "$install_dir/$name/bin/clang" ]; then
  scratch=$(mktemp -d)
  trap 'rm -rf "$scratch"' EXIT
  curl -fsSL "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-${version%%.*}/$name.tar.gz" -o "$scratch/$name.tar.gz"
  actual="$(python3 -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$scratch/$name.tar.gz")"
  [ "$actual" = "$sum" ] || { echo "install-wasi-sdk: $name.tar.gz does not match its checksum" >&2; exit 1; }
  mkdir -p "$install_dir"
  tar -xzf "$scratch/$name.tar.gz" -C "$install_dir"
fi
"$install_dir/$name/bin/clang" --version >&2
cd "$install_dir/$name" && pwd
