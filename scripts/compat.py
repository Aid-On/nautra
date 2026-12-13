#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
import argparse, os, pathlib, subprocess, sys, tempfile, time

common = [
    ["sh", "-c", "head -2 /etc/os-release"],
    ["ls", "/"],
    ["sh", "-c", "echo $((6 * 7)) $HOME $PATH"],
    ["id"],
    ["uname", "-sm"],
    ["sh", "-c", "mkdir -p /tmp/a/b && echo x > /tmp/a/b/f && cat /tmp/a/b/f && ls -R /tmp/a"],
    ["sh", "-c", "seq 1 5 | sort -r | tr '\\n' ' '"],
]

images = {
    "docker.io/library/alpine:3.22": [],
    "docker.io/library/busybox:1.37": [["busybox", "--help"]],
    "docker.io/library/python:3.13-alpine": [["python3", "-c", "import json, sys; print(json.dumps({'v': sys.version_info[:2]}))"]],
    "docker.io/library/python:3.13-slim": [["python3", "-c", "import sqlite3; print(sqlite3.sqlite_version)"]],
    "docker.io/library/debian:bookworm-slim": [["sh", "-c", "dpkg -l | wc -l"], ["apt-get", "--version"]],
    "docker.io/library/ubuntu:24.04": [["sh", "-c", "dpkg -l | wc -l"], ["bash", "-c", "for i in 1 2 3; do echo $i; done"]],
    "docker.io/library/node:22-alpine": [["node", "-e", "console.log([1, 2, 3].map((x) => x * 2).join(','))"]],
    "docker.io/library/node:22-slim": [["node", "-e", "console.log(require('os').platform())"]],
    "docker.io/library/redis:7-alpine": [["redis-server", "--version"]],
    "docker.io/library/ruby:3.3-alpine": [["ruby", "-e", "puts [1, 2, 3].sum"]],
}

parser = argparse.ArgumentParser()
parser.add_argument("nautra")
parser.add_argument("--floor", default="")
parser.add_argument("--only", default="")
args = parser.parse_args()
nautra = pathlib.Path(args.nautra).resolve()
home = pathlib.Path(os.environ.get("COMPAT_HOME") or tempfile.mkdtemp())
base = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"], "NAUTRA_HOME": str(home)}
for name in ["NAUTRA_LINUX_HELPER", "NAUTRA_KERNEL_WASM"]:
    if os.environ.get(name):
        base[name] = os.environ[name]


def run(route, image, command):
    env = {**base, **({"NAUTRA_LINUX_RUNNER": "helper"} if route == "helper" else {})}
    try:
        done = subprocess.run([str(nautra), "run", "--linux", "-q", image, *command], env=env, capture_output=True, text=True, timeout=int(os.environ.get("COMPAT_TIMEOUT") or 600))
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return -1, "", "timed out"


agree = total = 0
rows = []
for image, own in images.items():
    if args.only and args.only not in image:
        continue
    pulled = run("kernel", image, ["true"])
    if pulled[0] != 0 and "not found" in pulled[2] and "true" not in pulled[2]:
        print(f"skip {image}: {pulled[2].strip()[-200:]}", flush=True)
        continue
    here = 0
    cases = common + own
    for command in cases:
        total += 1
        began = time.time()
        expected = run("helper", image, command)
        middle = time.time()
        got = run("kernel", image, command)
        ended = time.time()
        same = expected[:2] == got[:2]
        here += same
        agree += same
        shown = " ".join(command)[:70]
        print(f"{'ok  ' if same else 'DIFF'} {image.split('/')[-1]:24} {shown}  ({middle - began:.1f}s / {ended - middle:.1f}s)", flush=True)
        if not same:
            print(f"      unkernel: {expected[0]} {expected[1][-200:]!r}")
            print(f"      nautra:   {got[0]} {got[1][-200:]!r} {got[2][-300:]!r}")
    rows.append((image, here, len(cases)))

print()
for image, here, count in rows:
    print(f"{here:3}/{count:<3} {image}")
print(f"{agree} of {total} agree")
if args.floor:
    floor = int(pathlib.Path(args.floor).read_text().split()[0])
    if agree < floor:
        sys.exit(f"{agree} agree, under the floor of {floor} ({args.floor})")
    if agree > floor:
        print(f"{agree} agree, over the floor of {floor}: raise {args.floor}")
