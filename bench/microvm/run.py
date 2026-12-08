# SPDX-License-Identifier: Apache-2.0
"""Boots each virtual machine again and again and times it.

For each repetition and each variant (taken in turn, so that a slow moment of
the host falls on every variant alike): QEMU is started; when the guest prints that
it listens, a POST is sent to the forwarded port (again every 2 ms until one
is answered with 200), then the
machine is left idle for IDLE seconds, the last memory line the guest printed
is taken, and the RSS of the QEMU process is read. Then QEMU is ended.

  python3 run.py OUT_DIR [REPS]

Reads `out/` (made by build.sh). Writes OUT_DIR/runs.jsonl, one line per
boot, and OUT_DIR/console-<variant>-<n>.txt, what the guest printed.
"""

import json
import os
import re
import socket
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "out")
PORT = 18080
IDLE = float(os.environ.get("IDLE", "4"))
MEM = os.environ.get("MEM", "256M")
NET = "ip=10.0.2.15::10.0.2.2:255.255.255.0::eth0:off"
# The kernel's own messages are not printed (quiet): writing them to the
# serial port is slow and would be measured with the boot.
BASE_CMDLINE = f"console=ttyS0 quiet reboot=t panic=-1 {NET} NAUTRA_INIT_REPORT=1"


def variants():
    # The same nautra and echo.wasm started as an ordinary process on the host,
    # with no virtual machine: what the machine adds is the difference.
    yield {"name": "nautra-host", "command": [os.path.join(OUT, "nautra"), "run", "-f", os.path.join(OUT, "host-invoke.toml")]}
    # The distribution's kernel finds the virtio device through ACPI, which
    # QEMU's microvm machine provides by default. The small kernel has no
    # ACPI: QEMU is told not to provide it, and the device is named on the
    # command line (QEMU would append it itself, but after `--`, where it
    # would become an argument of the first process).
    # rtc=on: with microvm's default the distribution's kernel waits about
    # 1.8 s, twice, for a clock that does not answer.
    # The small kernel is given as an uncompressed ELF file, which QEMU starts
    # at its PVH entry point: no decompression, no real-mode setup. The
    # distribution's kernel is given as the compressed bzImage it ships as;
    # started at its PVH entry instead, it stopped with an oops early on.
    kernels = [("distro", os.path.join(OUT, "vmlinuz-distro"), "microvm,rtc=on", "")]
    if os.path.exists(os.path.join(OUT, "vmlinux-small")):
        kernels.append(("small", os.path.join(OUT, "vmlinux-small"), "microvm,rtc=on,acpi=off,auto-kernel-cmdline=off", "virtio_mmio.device=512@0xfeb00e00:12 "))
    for kname, kernel, machine, extra in kernels:
        yield {
            "name": f"nautra-{kname}",
            "kernel": kernel,
            "machine": machine,
            "initrd": os.path.join(OUT, "initramfs-nautra.cpio"),
            "append": f"{BASE_CMDLINE} {extra}rdinit=/nautra -- run -f /invoke.toml",
        }
        yield {
            "name": f"plain-{kname}",
            "kernel": kernel,
            "machine": machine,
            "initrd": os.path.join(OUT, "initramfs-plain.cpio"),
            "append": f"{BASE_CMDLINE} {extra}rdinit=/init",
        }


def qemu_args(v):
    return [
        "qemu-system-x86_64",
        "-M", v["machine"],
        "-enable-kvm", "-cpu", "host", "-smp", "1", "-m", MEM,
        "-nodefaults", "-no-user-config", "-display", "none", "-no-reboot",
        "-serial", "stdio",
        "-kernel", v["kernel"], "-initrd", v["initrd"], "-append", v["append"],
        "-netdev", f"user,id=n0,hostfwd=tcp:127.0.0.1:{PORT}-:8080",
        "-device", "virtio-net-device,netdev=n0",
    ]


REQUEST = b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc"
# The line each server prints once it listens.
READY = re.compile(r"each POST runs the workload|serving on port")


def post_once():
    """One POST; True when the answer is 200."""
    try:
        with socket.create_connection(("127.0.0.1", PORT), timeout=10) as s:
            s.sendall(REQUEST)
            data = b""
            while b"\r\n\r\n" not in data:
                chunk = s.recv(4096)
                if not chunk:
                    break
                data += chunk
            return data.startswith(b"HTTP/1.1 200")
    except OSError:
        return False


def rss_kib(pid):
    with open(f"/proc/{pid}/status") as f:
        for line in f:
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    return 0


def boot(v, console_path):
    lines = []
    ready = threading.Event()
    t0 = time.monotonic()
    if "command" in v:
        env = {"PATH": "/usr/bin:/bin", "HOME": OUT, "NAUTRA_HOME": os.path.join(OUT, "home")}
        p = subprocess.Popen(v["command"], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    else:
        p = subprocess.Popen(qemu_args(v), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def read():
        for raw in p.stdout:
            line = raw.decode(errors="replace").rstrip("\r\n")
            lines.append((time.monotonic() - t0, line))
            if READY.search(line):
                ready.set()

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    # The first request is sent when the server says it listens, read from
    # the serial console as it is printed. Sending earlier does not work with
    # QEMU's user network: it accepts on the host at once, and a connection
    # made before the guest's network is up waits a second or more for TCP to
    # try again.
    first = None
    if ready.wait(30):
        while time.monotonic() - t0 < 30 and p.poll() is None:
            if post_once():
                first = time.monotonic() - t0
                break
            time.sleep(0.002)
    if first is not None:
        time.sleep(IDLE)
    host_rss = rss_kib(p.pid) if p.poll() is None else 0
    host_process = "command" in v
    p.terminate()
    try:
        p.wait(10)
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()
    reader.join(2)
    with open(console_path, "w") as f:
        for t, line in lines:
            f.write(f"{t * 1000:9.1f} {line}\n")
    result = {"variant": v["name"], "first_response_ms": None if first is None else round(first * 1000, 1)}
    result["host_rss_kib" if host_process else "qemu_rss_kib"] = host_rss
    for t, line in lines:
        m = re.search(r"pid \d+, ([\d.]+) ms after the kernel started", line)
        if m:
            result["pid1_guest_ms"] = float(m.group(1))
            result["pid1_seen_host_ms"] = round(t * 1000, 1)
        if READY.search(line) and "listening_seen_host_ms" not in result:
            result["listening_seen_host_ms"] = round(t * 1000, 1)
        m = re.search(r"report rss_kib=(\d+) system_used_kib=(\d+) pid1_rss_kib=(\d+)", line)
        if m:
            result["guest_rss_kib"], result["guest_used_kib"], result["pid1_rss_kib"] = map(int, m.groups())
    return result


def main():
    out_dir = sys.argv[1]
    reps = int(sys.argv[2]) if len(sys.argv) > 2 else 10
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(OUT, "host-invoke.toml"), "w") as f:
        f.write(f'[agent]\nimage = "{OUT}/echo.wasm"\nmemory = "32m"\ntimeout = "25s"\n\n[invoke]\nlisten = "127.0.0.1:{PORT}"\nopen = true\n')
    vs = list(variants())
    with open(os.path.join(out_dir, "qemu.txt"), "w") as f:
        for v in vs:
            f.write(v["name"] + ": " + " ".join(v.get("command") or qemu_args(v)) + "\n")
    with open(os.path.join(out_dir, "runs.jsonl"), "a") as f:
        for n in range(reps):
            for v in vs:
                r = boot(v, os.path.join(out_dir, f"console-{v['name']}-{n}.txt"))
                r["rep"] = n
                print(json.dumps(r), flush=True)
                f.write(json.dumps(r) + "\n")


if __name__ == "__main__":
    main()
