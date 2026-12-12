#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
nautra=$1
check=$2
lines=$3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
split -l 300000 "$lines" "$work/part."
status=0
for part in "$work"/part.*; do
  out=$("$nautra" run -m 4g -i "$check" < "$part" 2>/dev/null)
  echo "$out" | tail -n 61
  echo "$out" | tail -n 1 | grep -q "differ 0$" || status=1
done
exit $status
