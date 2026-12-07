#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Compares a build of main (nautra-base) with the THP change (nautra-lean):
# memory of a waiting run, start, compute, and 50 waiting at once.
# Runs inside nb-bench on the VM, with both binaries in /o and the guests in /w.
set -eu
mem() { sleep 600 | $1 run -i /w/echo.wasm >/dev/null 2>&1 & p=$!; sleep 1.5; echo "$(basename $1): $(grep -E "^(VmRSS|RssAnon|Threads)" /proc/$p/status | tr -s " \t\n" " ")"; kill $p; pkill -x sleep || true; sleep 0.5; }
cp /o/nautra-base /o/nautra-lean /usr/local/bin/
for i in 1 2 3; do mem /usr/local/bin/nautra-base; mem /usr/local/bin/nautra-lean; done
echo "== start"
hyperfine -N --style basic --warmup 10 --runs 300 -n base 'nautra-base run /w/hello.wasm' -n lean 'nautra-lean run /w/hello.wasm' 2>&1 | grep -E "^Benchmark|Time"
hyperfine -N --style basic --warmup 5 --runs 100 -n base 'sh -c "echo x | nautra-base run -i /w/probe.wasm"' -n lean 'sh -c "echo x | nautra-lean run -i /w/probe.wasm"' 2>&1 | grep -E "^Benchmark|Time"
echo "== cpu"
hyperfine -N --style basic --warmup 2 --runs 15 -n base 'nautra-base run /w/mix.wasm 300000000' -n lean 'nautra-lean run /w/mix.wasm 300000000' 2>&1 | grep -E "^Benchmark|Time"
echo "== density"
for b in base lean; do ln -sf /usr/local/bin/nautra-$b /usr/local/bin/nautra; printf "%s " $b; python3 /w/density.py nautra 50; done
python3 /w/density.py docker 50
