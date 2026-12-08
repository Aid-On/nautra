# SPDX-License-Identifier: Apache-2.0
# Starts N instances of echo that wait on stdin, all at once, and measures how
# much of the VM's memory they hold and how long it took until all were up.
# The last line printed is the same result as JSON.
#
#   density.py nautra|wasmtime|crun|runc|docker N
import json, subprocess, sys, time, uuid


def available():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024  # MiB


def settle():
    time.sleep(3)
    return available()


def rss_of(pids):
    total = 0
    for pid in pids:
        for line in open(f"/proc/{pid}/status"):
            if line.startswith("VmRSS:"):
                total += int(line.split()[1])
    return total // 1024


kind, n = sys.argv[1], int(sys.argv[2])
before = settle()
start = time.perf_counter()
result = {"kind": kind, "n": n}
if kind == "docker":
    ids = []
    for _ in range(n):
        ids.append(subprocess.run(["docker", "run", "-d", "-i", "--network", "none", "nb-echo:native"],
                                  capture_output=True, check=True, text=True).stdout.strip())
    up = time.perf_counter() - start
    after = settle()
    note = "includes containerd-shim and runc state per container"
    subprocess.run(["docker", "rm", "-f", *ids], capture_output=True)
else:
    command = {
        "nautra": lambda: ["nautra", "run", "-i", "/w/echo.wasm"],
        "wasmtime": lambda: ["wasmtime", "run", "/w/echo.wasm"],
        # Each container waits on its stdin; crun and runc stay as its parent.
        "crun": lambda: ["crun", "run", "--bundle", "/b/echo", f"nb-{uuid.uuid4().hex[:12]}"],
        "runc": lambda: ["runc", "run", "--bundle", "/b/echo", f"nb-{uuid.uuid4().hex[:12]}"],
    }[kind]
    held = [subprocess.Popen(command(), stdin=subprocess.PIPE, stdout=subprocess.PIPE) for _ in range(n)]
    # Up means the processes were started; every kind gets the same settle time.
    up = time.perf_counter() - start
    after = settle()
    result["process_rss_mib"] = rss_of(p.pid for p in held)
    note = f"process RSS total {result['process_rss_mib']} MiB"
    for p in held:
        p.stdin.write(b"x")
        p.stdin.close()
    for p in held:
        out = p.stdout.read()
        p.wait()
        assert out.strip() == b"got 1 chars", (kind, out)
result.update(up_s=round(up, 3), used_mib=before - after)
print(f"{kind}: {n} up in {up:.2f} s; VM memory used +{before - after} MiB ({note})")
print(json.dumps(result))
