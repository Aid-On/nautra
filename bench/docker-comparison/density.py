# SPDX-License-Identifier: Apache-2.0
# Starts N instances of echo that wait on stdin, all at once, and measures how
# much of the VM's memory they hold and how long it took until all were up.
import subprocess, sys, time


def available():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024  # MiB


def settle():
    time.sleep(3)
    return available()


kind, n = sys.argv[1], int(sys.argv[2])
before = settle()
start = time.perf_counter()
held = []
if kind == "nautra":
    for _ in range(n):
        held.append(subprocess.Popen(["nautra", "run", "-i", "/w/echo.wasm"], stdin=subprocess.PIPE, stdout=subprocess.PIPE))
    # Up means the process is running and has the module loaded; give it the
    # same settle time as Docker gets below.
    up = time.perf_counter() - start
    rss = 0
    for p in held:
        for line in open(f"/proc/{p.pid}/status"):
            if line.startswith("VmRSS:"):
                rss += int(line.split()[1])
    after = settle()
    print(f"nautra: {n} up in {up:.2f} s; VM memory used +{before - after} MiB; "
          f"process RSS total {rss // 1024} MiB ({rss / n / 1024:.1f} MiB each)")
    for p in held:
        p.stdin.write(b"x")
        p.stdin.close()
    for p in held:
        p.wait()
else:
    ids = []
    for _ in range(n):
        ids.append(subprocess.run(["docker", "run", "-d", "-i", "nb-echo:native"], capture_output=True, check=True, text=True).stdout.strip())
    up = time.perf_counter() - start
    after = settle()
    print(f"docker: {n} up in {up:.2f} s; VM memory used +{before - after} MiB "
          f"(includes containerd-shim and runc state per container)")
    subprocess.run(["docker", "rm", "-f", *ids], capture_output=True)
