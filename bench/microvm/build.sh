#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds everything a boot needs into out/, on an x86-64 Ubuntu 24.04 machine
# with the packages of setup.sh, Rust 1.97 or newer with the
# x86_64-unknown-linux-musl target, and Almide installed by
# scripts/install-almide.sh. Uses sudo to make /dev/console in the initramfs
# and to read the distribution's kernel.
#
#   out/nautra                  nautra, built as the release builds it
#   out/echo.wasm, out/echo     the same Almide program as wasm and as a
#                               static Linux binary
#   out/plain-init              the baseline first process (src/plain-init.c)
#   out/initramfs-nautra.cpio   /nautra, /invoke.toml, /echo.wasm, /dev/console
#   out/initramfs-plain.cpio    /init, /echo, /dev/console
#   out/vmlinuz-distro          the kernel this machine boots
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
almide="$repo/.tools/almide/almide"
out="$here/out"
mkdir -p "$out"

# nautra: as .github/workflows/release.yml builds it, then stripped.
(cd "$repo" && "$almide" build src/main.almd --release --target-cpu portable --target linux-musl -o target/nautra | tail -1)
cp "$repo/target/nautra" "$out/nautra"
strip "$out/nautra"
if readelf -d "$out/nautra" | grep -q NEEDED; then echo "nautra is not static"; exit 1; fi

"$almide" build "$here/src/echo.almd" --target wasm -o "$out/echo.wasm" | tail -1
"$almide" build "$here/src/echo.almd" --release --target linux-musl -o "$out/echo" | tail -1
strip "$out/echo"
musl-gcc -static -Os -o "$out/plain-init" "$here/src/plain-init.c"
strip "$out/plain-init"

# Each initramfs is an uncompressed cpio archive: the kernel unpacks it
# without a decompressor, and both are small. Made as root, for the device.
make_initramfs() {
  local name="$1"; shift
  local root
  root="$(mktemp -d)"
  sudo install -d -m 0755 "$root/dev" "$root/proc"
  sudo mknod -m 0600 "$root/dev/console" c 5 1
  while [ $# -gt 0 ]; do
    sudo install -m "$3" "$1" "$root/$2"
    shift 3
  done
  (cd "$root" && sudo find . -print0 | sudo cpio --null -o -H newc --owner=0:0 --quiet) > "$out/initramfs-$name.cpio"
  sudo rm -rf "$root"
}
make_initramfs nautra "$out/nautra" nautra 0755 "$here/src/invoke.toml" invoke.toml 0644 "$out/echo.wasm" echo.wasm 0644
make_initramfs plain "$out/plain-init" init 0755 "$out/echo" echo 0755

sudo cat "/boot/vmlinuz-$(uname -r)" > "$out/vmlinuz-distro"
ls -l "$out"
