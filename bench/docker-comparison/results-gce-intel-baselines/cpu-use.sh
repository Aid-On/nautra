#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# How much CPU each server uses at 32 at a time (100% = one core).
cd /w
nautra run -f invoke.toml > /dev/null 2>&1 & A=$!
wasmtime serve -Scli --addr 127.0.0.1:8090 --max-instance-reuse-count 1 web_echo.wasm > /dev/null 2>&1 & B=$!
sleep 2; printf abc > /tmp/b
for s in "nautra-invoke $A 8080" "wasmtime-serve-fresh $B 8090"; do set -- $s
  BODY=/tmp/b wrk -t4 -c32 -d8s -s post.lua http://127.0.0.1:$3/ > /tmp/w.txt & W=$!
  sleep 3; echo "$1: $(ps -o %cpu=,nlwp= -p $2 | tr -s ' ') (cpu% since start, threads); top 5s:"; top -b -d 4 -n 2 -p $2 | grep -A1 PID | tail -1
  wait $W; grep Requests/sec /tmp/w.txt
done
kill $A $B
