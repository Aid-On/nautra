#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
out=$1
mkdir -p "$out"
curl -sfL -o "$out/busybox.apk" https://dl-cdn.alpinelinux.org/alpine/v3.22/main/aarch64/busybox-static-1.37.0-r21.apk
echo "0abd6363fa000084690b08e3df5500c3ea890a641d6807666c06ad2b0fa60541  $out/busybox.apk" | sha256sum -c -
tar xzf "$out/busybox.apk" -C "$out" bin/busybox.static 2>/dev/null
id=$(docker create --platform linux/arm64 mirror.gcr.io/library/python:3.13-alpine)
mkdir -p "$out/py"
for f in /lib/ld-musl-aarch64.so.1 /usr/lib/libcrypto.so.3 /usr/local/lib/libpython3.13.so.1.0 /usr/local/lib/python3.13/lib-dynload; do
  docker cp -L "$id:$f" "$out/py/" >/dev/null
done
docker rm "$id" >/dev/null
