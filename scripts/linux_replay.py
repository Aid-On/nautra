#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A Linux run recorded and replayed (ADR-0015).

    python3 scripts/linux_replay.py target/nautra [--runs N]

Needs mirror.gcr.io, for python:3.13-alpine."""
import hashlib, os, pathlib, shutil, signal, subprocess, sys, tempfile, time

nautra = pathlib.Path(sys.argv[1]).resolve()
runs = int(sys.argv[sys.argv.index("--runs") + 1]) if "--runs" in sys.argv else 1
work = pathlib.Path(tempfile.mkdtemp())
home = pathlib.Path(os.environ.get("LINUX_GUEST_CACHE", work)) / "replay-home"
IMAGE = "mirror.gcr.io/library/python:3.13-alpine"
ORDER = 'import sys\nprint({"a", "b", "c", "d", "e"})\nprint({"f", "g", "h", "i"}, file=sys.stderr)\nsys.exit(7)'
THREADS = """
import hashlib, threading
log = []
def add(k):
    for i in range(60000): log.append(k)
all = [threading.Thread(target=add, args=(k,)) for k in range(3)]
[t.start() for t in all]; [t.join() for t in all]
print(sum(a != b for a, b in zip(log, log[1:])), hashlib.sha256(bytes(log)).hexdigest())
"""
WAYS = {"interpreter": {"NAUTRA_KERNEL_JIT": "off"}, "first run": {}, "later run": {}}
TRACED = {"NAUTRA_KERNEL_TRACE": "1"}
failed = []


def expect(name, condition, detail=""):
    print(("ok   " if condition else "FAIL ") + name + ("" if condition else f": {str(detail)[-900:]}"), flush=True)
    if not condition:
        failed.append(name)


def forget():
    for kept in (home / "cache/compiled").glob("translated*"):
        gone = kept.with_name(f"gone-{time.time_ns()}")
        kept.rename(gone)
        shutil.rmtree(gone, ignore_errors=True)


def line(code, *options):
    return [str(nautra), "run", "--linux", "-q", *options, IMAGE, "python3", "-c", code]


def run(code, *options, way="later run", **env):
    if way == "first run":
        forget()
    return subprocess.run(line(code, *options), env={**os.environ, "NAUTRA_HOME": str(home), **WAYS[way], **env}, capture_output=True, timeout=900, stdin=subprocess.DEVNULL)


def seen(done):
    return done.returncode, done.stdout, done.stderr


expect("the image runs", run("print(1)").stdout == b"1\n")
tapes = {}
for name, code in {"set order": ORDER, "three threads": THREADS}.items():
    outputs = set()
    for way in WAYS:
        for k in range(runs):
            tape = work / f"{name}-{way}-{k}".replace(" ", "-")
            first = run(code, way=way, NAUTRA_KERNEL_RECORD=str(tape), **TRACED)
            outputs.add(first.stdout)
            tapes[name] = tape
            for again in WAYS:
                second = run(code, way=again, NAUTRA_KERNEL_REPLAY=str(tape), **TRACED)
                expect(f"{name}, recorded by {way}, replayed by {again}: every call, the output and the exit code", seen(first) == seen(second) and first.returncode == (7 if code is ORDER else 0), (first.returncode, second.returncode, second.stderr))
    expect(f"{name}: the recordings differ from one another", len(outputs) > 1, len(outputs))

tape = tapes["set order"]
good = tape.read_bytes()
expect("a record is readable by its owner alone", tape.stat().st_mode & 0o777 == 0o600, oct(tape.stat().st_mode))
again = run(ORDER, NAUTRA_KERNEL_RECORD=str(tape))
expect("a record is never written over", again.returncode == 125 and tape.read_bytes() == good, seen(again))
quiet = run(ORDER, NAUTRA_KERNEL_REPLAY=str(tape))
expect("a traced record replays untraced, and says what was not compared", quiet.returncode == 7 and b"standard error was not compared" in quiet.stderr, seen(quiet))

hurt = work / "hurt"
for name, data in {
    "one byte changed": good[: len(good) // 2] + bytes([good[len(good) // 2] ^ 1]) + good[len(good) // 2 + 1 :],
    "its second half missing": good[: len(good) // 2],
    "its last byte missing": good[:-1],
    "a byte added": good + b"\0",
    "nothing but its first line": good.split(b"\n")[0] + b"\n",
    "nothing in it": b"",
}.items():
    hurt.write_bytes(data)
    done = run(ORDER, NAUTRA_KERNEL_REPLAY=str(hurt))
    expect(f"a record with {name} is refused before the program starts", done.returncode == 125 and done.stdout == b"" and done.stderr.count(b"\n") == 1, seen(done))



def number(data, at):
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return at, (value >> 1) ^ -(value & 1)


def without_a_slice(data):
    at = data.index(b"\n", data.index(b"\n") + 1) + 1
    while data[at] != 3:
        if data[at] == 1:
            at, _ = number(data, at + 2)
        else:
            at, length = number(data, at + 1)
            at += length
    end, _ = number(data, at + 1)
    end, _ = number(data, end)
    return data[:at] + data[end:]


body = good[:-32]
for name, data in {"a slice end": without_a_slice(body), "the output's digest": body[:-64] + bytes([body[-64] ^ 1]) + body[-63:]}.items():
    hurt.write_bytes(data + hashlib.sha256(data).digest())
    done = run(ORDER, NAUTRA_KERNEL_REPLAY=str(hurt))
    expect(f"a record made again without {name} ends with exit code 3", done.returncode == 3 and b"the run left its record" in done.stderr and b"backtrace" not in done.stderr, seen(done))

for name, done in {
    "command": run("print(1)", NAUTRA_KERNEL_REPLAY=str(tape)),
    "environment": run(ORDER, "-e", "A=1", NAUTRA_KERNEL_REPLAY=str(tape)),
    "memory": run(ORDER, "--memory", "512m", NAUTRA_KERNEL_REPLAY=str(tape)),
}.items():
    expect(f"a record is refused with another {name}", done.returncode == 125 and b"another image, command or settings" in done.stderr, seen(done))

shared = work / "shared"
shared.mkdir()
for name, options in {"standard input": ["-i"], "a shared directory": ["-v", f"{shared}:/work"], "a network": ["--allow-net", "example.com:443"]}.items():
    none = work / "none"
    done = run(ORDER, *options, NAUTRA_KERNEL_RECORD=str(none))
    expect(f"a run with {name} is not recorded", done.returncode == 125 and b"cannot be recorded or replayed yet" in done.stderr and not none.exists(), seen(done))


def stopped(name, *options, after=None):
    part = work / name
    begun = subprocess.Popen(line("import time\nprint('up', flush=True)\ntime.sleep(60)", *options), env={**os.environ, "NAUTRA_HOME": str(home), "NAUTRA_KERNEL_RECORD": str(part)}, stdout=subprocess.PIPE, stderr=subprocess.PIPE, stdin=subprocess.DEVNULL)
    begun.stdout.readline()
    if after:
        begun.send_signal(after)
    _, said = begun.communicate(timeout=120)
    expect(f"a run stopped by {name} says its record is not whole", b"cannot be replayed" in said, said)
    done = run("import time\nprint('up', flush=True)\ntime.sleep(60)", *options, NAUTRA_KERNEL_REPLAY=str(part))
    expect(f"the record of a run stopped by {name} is refused", done.returncode == 125 and done.stdout == b"", seen(done))


stopped("a signal", after=signal.SIGTERM)
stopped("a deadline", "--timeout", "8s")

sys.exit(f"{len(failed)} failed" if failed else 0)
