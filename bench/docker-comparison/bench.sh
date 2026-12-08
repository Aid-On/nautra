#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Runs inside nb-bench with the Docker socket mounted (run.sh does this).
# Every number is taken inside the same Linux VM.
set -eu
R=/r
mkdir -p $R

echo "== 1. start, print one line, exit"
hyperfine -N --style basic --warmup 5 --runs 200 --export-json $R/start.json \
  -n native '/w/hello.linux' \
  -n nautra 'nautra run /w/hello.wasm'
hyperfine --style basic --warmup 3 --runs 60 --export-json $R/start-docker.json \
  -n docker 'docker run --rm nb-hello:native'
if [ -f /w/probe.wasm ]; then
  hyperfine -N --style basic --warmup 5 --runs 100 --export-json $R/start-probe.json \
    -n 'nautra (pqc-litmus probe)' 'sh -c "echo x | nautra run -i /w/probe.wasm"'
fi

echo "== 2. CPU: 300 million rounds of xorshift64"
hyperfine -N --style basic --warmup 2 --runs 15 --export-json $R/cpu.json \
  -n native '/w/mix.linux 300000000' \
  -n nautra 'nautra run /w/mix.wasm 300000000'
hyperfine --style basic --warmup 2 --runs 15 --export-json $R/cpu-docker.json \
  -n docker 'docker run --rm nb-mix:native 300000000'

echo "== 3. one request, one fresh isolated run"
nautra run -f /w/invoke.toml >/tmp/invoke.log 2>&1 &
INV=$!
for i in $(seq 50); do curl -s -o /dev/null -d x http://127.0.0.1:8080/ && break; sleep 0.1; done
hyperfine --style basic --warmup 10 --runs 300 --export-json $R/request.json \
  -n nautra-invoke 'curl -s -d abc http://127.0.0.1:8080/'
hyperfine --style basic --warmup 3 --runs 60 --export-json $R/request-docker.json \
  -n docker-run 'sh -c "echo abc | docker run --rm -i nb-echo:native"' \
  -n docker-run-no-network 'sh -c "echo abc | docker run --rm -i --network none nb-echo:native"'
# Not a fresh isolated run: every exec shares the one container. The floor of
# what Docker takes for a request when isolation between requests is given up.
docker run -d --name nb-warm -i nb-echo:native >/dev/null
hyperfine --style basic --warmup 3 --runs 60 --export-json $R/request-docker-exec.json \
  -n docker-exec 'sh -c "echo abc | docker exec -i nb-warm /app"'
docker rm -f nb-warm >/dev/null

echo "== 4. throughput, each request a fresh isolated run"
awk '/VmRSS/{print "invoke server idle: RSS " int($2/1024) " MiB"}' /proc/$INV/status
for c in 1 14 28; do python3 /w/burst.py nautra $((c * 100)) $c; done
awk '/VmHWM/{print "invoke server peak RSS: " int($2/1024) " MiB"}' /proc/$INV/status
kill $INV
python3 /w/burst.py docker 56 1
python3 /w/burst.py docker 280 14

echo "== 5. 50 idle instances held open at once"
python3 /w/density.py nautra 50
python3 /w/density.py docker 50
