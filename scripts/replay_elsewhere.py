#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Records made on one machine, replayed on another (ADR-0015, step 3).

    python3 scripts/replay_elsewhere.py make target/nautra DIR
    python3 scripts/replay_elsewhere.py follow target/nautra DIR

Both are run from the same directory. Needs mirror.gcr.io, for
python:3.13-alpine and node:22-slim."""
import json, os, pathlib, platform, subprocess, sys

doing, nautra, where = sys.argv[1], pathlib.Path(sys.argv[2]).resolve(), pathlib.Path(sys.argv[3])
here = pathlib.Path(__file__).resolve().parent / "replay"
WAYS = {"translated": {}, "interpreted": {"NAUTRA_KERNEL_JIT": "off"}}
RUNS = {
    "python": ["mirror.gcr.io/library/python:3.13-alpine", "python3", "-c", (here / "numbers.py").read_text()],
    "node": ["mirror.gcr.io/library/node:22-slim", "node", "-e", (here / "numbers.js").read_text()],
}
failed = 0


def run(way, *words):
    return subprocess.run([str(nautra), *map(str, words)], env={**os.environ, **WAYS[way]}, stdin=subprocess.DEVNULL, capture_output=True, timeout=1500)


if doing == "make":
    where.mkdir(parents=True, exist_ok=True)
    for name, words in RUNS.items():
        for way in WAYS:
            done = run(way, "run", "--linux", "-q", "--record", where / f"{name}-{way}.record", *words)
            print(name, way, "recorded, exit", done.returncode, done.stderr[-900:] if done.returncode else "", flush=True)
            (where / f"{name}-{way}.out").write_bytes(done.stdout)
            failed += done.returncode != 0
else:
    records = sorted(where.glob("*.record"))
    if len(records) != len(RUNS) * len(WAYS):
        sys.exit(f"{len(records)} records in {where}, and {len(RUNS) * len(WAYS)} were made")
    for record in records:
        with record.open("rb") as file:
            made_on = json.loads(file.readline())["processor"]
        for way in WAYS:
            done = run(way, "replay", record)
            same = done.returncode == 0 and done.stdout == record.with_suffix(".out").read_bytes()
            print("ok  " if same else "FAIL", record.stem, "made on", made_on, way, "on", platform.machine(), "" if same else (done.returncode, done.stderr[-900:]), flush=True)
            failed += not same
sys.exit(f"{failed} failed" if failed else 0)
