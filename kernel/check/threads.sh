#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
nautra=$(realpath "$1")
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cc -nostdlib -static -o "$work/threads" "$here/threads.S"
wanted="every addition of both threads is kept"
status=0
say() {
  if [ "$2" = "$wanted" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; status=1; fi
}
say "on the processor" "$("$work/threads" 2>&1 || true)"
for jit in on off; do
  say "on nautra's kernel, translation $jit" "$(NAUTRA_KERNEL_JIT=$jit "$nautra" run --linux -q -v "$work:/t:ro" mirror.gcr.io/library/alpine:3.22 /t/threads 2>&1 || true)"
done
exit $status
