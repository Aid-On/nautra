#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
cd "$(dirname "$0")/../guest/linux"
out=$(cd ../.. && mkdir -p target/linux && cd target/linux && pwd)
CGO_ENABLED=0 GOOS=linux GOARCH=arm64 go build -trimpath -ldflags='-s -w' -o "$out/nautra-guest" .
