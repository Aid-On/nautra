#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# The THP build with mimalloc returning freed memory at once, and with lazily
# committed arenas; five rounds of 50 waiting at once against Docker.
# Runs inside nb-bench on the VM, with both binaries in /o and the guests in /w.
set -eu
cp /o/nautra-lean /usr/local/bin/; ln -sf /usr/local/bin/nautra-lean /usr/local/bin/nautra
mem() { sleep 600 | env "$@" run -i /w/echo.wasm >/dev/null 2>&1 & p=$!; sleep 1.5; echo "$*: $(grep -E "^(RssAnon|Threads)" /proc/$p/status | tr -s " \t\n" " ")"; kill $p; pkill -x sleep || true; sleep 0.5; }
mem nautra-lean
mem MIMALLOC_PURGE_DELAY=0 nautra-lean
mem MIMALLOC_ARENA_EAGER_COMMIT=0 nautra-lean
mem MIMALLOC_PURGE_DELAY=0 MIMALLOC_ARENA_EAGER_COMMIT=0 nautra-lean
hyperfine -N --style basic --warmup 5 --runs 100 -n lean 'sh -c "echo x | nautra-lean run -i /w/probe.wasm"' -n purge0 'sh -c "echo x | MIMALLOC_PURGE_DELAY=0 nautra-lean run -i /w/probe.wasm"' -n hello 'nautra-lean run /w/hello.wasm' -n hello-purge0 'env MIMALLOC_PURGE_DELAY=0 nautra-lean run /w/hello.wasm' 2>&1 | grep -E "^Benchmark|Time"
for r in 1 2 3; do
printf "lean "; python3 /w/density.py nautra 50
printf "purge0 "; MIMALLOC_PURGE_DELAY=0 python3 /w/density.py nautra 50
python3 /w/density.py docker 50
done
