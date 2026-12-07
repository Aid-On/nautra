# SPDX-License-Identifier: Apache-2.0
# Sends N requests, C at a time, each one a fresh isolated run of echo, and
# prints the wall time, the throughput and the latency percentiles.
# Nautra is called with http.client: urllib.request added spikes of a second
# and more of its own under concurrency, which curl and http.client did not see.
import http.client, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

kind, n, c = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])


def nautra(_):
    t = time.perf_counter()
    conn = http.client.HTTPConnection("127.0.0.1", 8080, timeout=60)
    conn.request("POST", "/", body=b"abc")
    body = conn.getresponse().read()
    conn.close()
    assert body.strip() == b"got 3 chars", body
    return time.perf_counter() - t


def docker(_):
    t = time.perf_counter()
    out = subprocess.run(["docker", "run", "--rm", "-i", "nb-echo:native"], input=b"abc", capture_output=True, check=True).stdout
    assert out.strip() == b"got 3 chars", out
    return time.perf_counter() - t


run = {"nautra": nautra, "docker": docker}[kind]
start = time.perf_counter()
with ThreadPoolExecutor(c) as pool:
    lat = sorted(pool.map(run, range(n)))
wall = time.perf_counter() - start
pct = lambda p: lat[min(len(lat) - 1, int(p * len(lat)))] * 1000
print(f"{kind}: {n} requests, {c} at a time: {wall:.2f} s, {n / wall:.1f} req/s, "
      f"p50 {pct(0.5):.1f} ms, p95 {pct(0.95):.1f} ms, p99 {pct(0.99):.1f} ms")
