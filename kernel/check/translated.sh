#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
nautra=$1
check=$2
lines=$3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
split -l 300000 "$lines" "$work/part."
one() {
  out=$("$nautra" run -m 4g -i "$check" < "$1" 2>/dev/null)
  echo "$out" | tail -n 61 > "$1.out"
  echo "$out" | tail -n 1 | grep -q "differ 0$"
}
export -f one
export nautra check
status=0
find "$work" -name 'part.*' | sort | xargs -P "$(nproc)" -I{} bash -c 'one "$1"' _ {} || status=1
cat "$work"/part.*.out
exit $status
