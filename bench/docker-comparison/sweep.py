# SPDX-License-Identifier: Apache-2.0
# One throughput point: N requests (or D seconds), C at a time, against one
# runner, for one workload. Prints one JSON line with req/s, p50 and p99.
#
#   sweep.py http   URL        BODY C SECONDS EXPECT
#   sweep.py proc   RUNNER WL  BODY C N       EXPECT
#
# HTTP runners (Nautra [invoke], Nautra -p, wasmtime serve) are driven by wrk
# with keep-alive connections, C connections; a Python client tops out below
# what wasmtime serve can do, and would measure itself. Process runners (crun,
# runc, docker run, docker exec) start one process per request from a pool of
# C threads, as a server that starts a container per request would.
import json, os, re, subprocess, sys, time, uuid
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))


def ms(text):
    n, unit = re.fullmatch(r"([\d.]+)(us|ms|s|m)", text).groups()
    return float(n) * {"us": 0.001, "ms": 1, "s": 1000, "m": 60000}[unit]


def http(url, body, c, seconds, expect):
    check = subprocess.run(["curl", "-sS", "--data-binary", f"@{body}", url], capture_output=True, check=True).stdout
    assert check.strip() == expect.encode(), check
    threads = min(c, 4)
    out = subprocess.run(
        ["wrk", "-t", str(threads), "-c", str(c), "-d", f"{seconds}s", "--latency", "--timeout", "30s",
         "-s", os.path.join(HERE, "post.lua"), url],
        env={**os.environ, "BODY": body}, capture_output=True, text=True, check=True).stdout
    if "Non-2xx" in out or "Socket errors" in out:
        raise SystemExit("wrk saw errors:\n" + out)
    rps = float(re.search(r"Requests/sec:\s+([\d.]+)", out).group(1))
    n = int(re.search(r"(\d+) requests in", out).group(1))
    p50 = ms(re.search(r"\s50%\s+(\S+)", out).group(1))
    p99 = ms(re.search(r"\s99%\s+(\S+)", out).group(1))
    return {"requests": n, "rps": rps, "p50_ms": p50, "p99_ms": p99}


def proc(runner, wl, body, c, n, expect):
    data = open(body, "rb").read()
    bundle = f"/b/{wl}"

    def command():
        name = f"nb-{uuid.uuid4().hex[:12]}"
        return {
            "crun": ["crun", "run", "--bundle", bundle, name],
            "runc": ["runc", "run", "--bundle", bundle, name],
            "docker-run": ["docker", "run", "--rm", "-i", "--network", "none", f"nb-{wl}:native"],
            "docker-exec": ["docker", "exec", "-i", f"nb-warm-{wl}", "/app"],
        }[runner]

    def one(_):
        cmd = command()
        t = time.perf_counter()
        out = subprocess.run(cmd, input=data, capture_output=True).stdout
        took = time.perf_counter() - t
        assert out.strip() == expect.encode(), (cmd, out)
        return took

    start = time.perf_counter()
    with ThreadPoolExecutor(c) as pool:
        lat = sorted(pool.map(one, range(n)))
    wall = time.perf_counter() - start
    pct = lambda p: lat[min(len(lat) - 1, int(p * len(lat)))] * 1000
    return {"requests": n, "rps": n / wall, "p50_ms": pct(0.5), "p99_ms": pct(0.99)}


if __name__ == "__main__":
    kind = sys.argv[1]
    if kind == "http":
        url, body, c, seconds, expect = sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), sys.argv[6]
        r = http(url, body, c, seconds, expect)
    else:
        runner, wl, body, c, n, expect = sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5]), int(sys.argv[6]), sys.argv[7]
        r = proc(runner, wl, body, c, n, expect)
    r["c"] = c
    print(json.dumps(r))
