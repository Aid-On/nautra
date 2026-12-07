#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# The THP build with fewer compiling threads (RAYON_NUM_THREADS=1).
# Runs inside nb-bench on the VM, with both binaries in /o and the guests in /w.
set -eu
cp /o/nautra-lean /usr/local/bin/; ln -sf /usr/local/bin/nautra-lean /usr/local/bin/nautra
mem() { sleep 600 | env "$@" run -i /w/echo.wasm >/dev/null 2>&1 & p=$!; sleep 1.5; echo "$*: $(grep -E "^(RssAnon|Threads)" /proc/$p/status | tr -s " \t\n" " ")"; kill $p; pkill -x sleep || true; sleep 0.5; }
mem nautra-lean
mem RAYON_NUM_THREADS=1 nautra-lean
mem RAYON_NUM_THREADS=1 TOKIO_WORKER_THREADS=1 nautra-lean
hyperfine -N --style basic --warmup 5 --runs 100 -n lean 'sh -c "echo x | nautra-lean run -i /w/probe.wasm"' -n lean-rayon1 'sh -c "echo x | RAYON_NUM_THREADS=1 nautra-lean run -i /w/probe.wasm"' -n hello-rayon1 'env RAYON_NUM_THREADS=1 nautra-lean run /w/hello.wasm' -n hello 'nautra-lean run /w/hello.wasm' 2>&1 | grep -E "^Benchmark|Time"
printf "rayon1 "; RAYON_NUM_THREADS=1 python3 /w/density.py nautra 50
printf "lean "; python3 /w/density.py nautra 50
python3 /w/density.py docker 50
