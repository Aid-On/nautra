#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --layer) args+=(--layer "/host$(realpath "$2")"); shift 2 ;;
    --file) args+=(--file "${2%%=*}=/host$(realpath "${2#*=}")"); shift 2 ;;
    --) args+=("$@"); break ;;
    *) args+=("$1"); shift ;;
  esac
done
exec "$NAUTRA_BIN" run -m 2g -i -v /:/host:ro "$KERNEL_WASM" "${args[@]}"
