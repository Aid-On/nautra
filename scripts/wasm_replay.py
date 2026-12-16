#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A Wasm run recorded and replayed: its clocks, random numbers, input and output.

    bash scripts/build-examples.sh && python3 scripts/wasm_replay.py target/nautra"""
import json, os, pathlib, pty, socket, subprocess, sys, tempfile, threading, time

nautra = pathlib.Path(sys.argv[1]).resolve()
guests = pathlib.Path(__file__).resolve().parent.parent / "target/wasm"
work = pathlib.Path(tempfile.mkdtemp()).resolve()
env = {**os.environ, "NAUTRA_HOME": str(work / "home")}
failed = []


def expect(name, condition, detail=""):
    print(("ok   " if condition else "FAIL ") + name + ("" if condition else f": {str(detail)[-900:]}"), flush=True)
    if not condition:
        failed.append(name)


def n(*words, given=b"", **more):
    done = subprocess.run([str(nautra), *map(str, words)], input=given, env={**env, **more}, capture_output=True, timeout=120, cwd=work)
    return done.returncode, done.stdout, done.stderr


def told(record):
    return [json.loads(line) for line in record.read_text().splitlines()]


def variant(name, entries):
    file = work / name
    file.write_text("".join(json.dumps(entry) + "\n" for entry in entries))
    return file


MATCHES = b"nautra: the run matches its record, and wrote the same: 0 exchange(s) replayed, nothing sent\n"

for kind, guest in {"module": "draw.wasm", "WASI 0.2 component": "draw.component.wasm", "WASI 0.3 component": "draw.p3.wasm"}.items():
    for size, given in {"a line": b"tide\n", "200 kB": b"0123456789" * 20000}.items():
        record = work / f"{guest}.{len(given)}.record"
        made = n("run", "-i", "--record", record, guests / guest, given=given)
        expect(f"{kind}, {size} of input: it runs", made[0] == 0 and given.strip() in made[1], made)
        time.sleep(1.1)
        other = n("run", "-i", guests / guest, given=given)
        expect(f"{kind}, {size} of input: another run differs", other[:2] != made[:2], other)
        for at in range(2):
            again = n("replay", record, given=b"something else")
            expect(f"{kind}, {size} of input: replay {at + 1} is the same", again == (made[0], made[1], made[2] + MATCHES), again)

    record = work / f"{guest}.5.record"
    entries = told(record)
    clocks = [at for at, entry in enumerate(entries) if "wall" in entry]
    expect(f"{kind}: every read of the clock is in the record", sum(len(entries[at]["wall"]) for at in clocks) == 10001, len(clocks))

    def altered(change):
        changed = json.loads(json.dumps(entries))
        change(changed)
        return n("replay", variant("altered.record", changed))

    def says(changed, name="stdout"):
        changed[-1][name] = "sha256:" + "0" * 64

    for what, change, why in [
        ("another output", lambda all: says(all), b"it wrote something else to stdout"),
        ("another stderr", lambda all: says(all, "stderr"), b"it wrote something else to stderr"),
        ("another exit code", lambda all: all[-1].update(exit=9), b"exit code 9"),
        ("another time", lambda all: all[clocks[-1]]["wall"].__setitem__(-1, 1000000000000000000), b"it wrote something else to stdout"),
        ("another seed", lambda all: all[0]["inputs"].update(seed="0" * 64), b"it wrote something else to stdout"),
        ("other input", lambda all: next(entry for entry in all if "stdin" in entry).update(stdin="dGlkZXM="), b"it wrote something else to stdout"),
        ("a time too many", lambda all: all[clocks[-1]]["wall"].append(1), b"less often than the recorded run"),
        ("a time too few", lambda all: all[clocks[-1]]["wall"].pop(), b"more often than the recorded run"),
        ("no word of the output", lambda all: [all[-1].pop(name) for name in ("stdout", "stderr")], b"does not say what the run wrote"),
    ]:
        left = altered(change)
        expect(f"{kind}: a record with {what} is not matched", left[0] == 3 and why in left[2] and MATCHES not in left[2], left)

    cut = variant("cut.record", entries[:clocks[0] + 1])
    with cut.open("a") as half:
        half.write('{"wall":[17')
    resumed = n("run", "--resume", cut)
    drawn = lambda done: done[1].splitlines()[1:]
    made = n("replay", record)
    expect(f"{kind}: a stopped run goes on with the numbers it had drawn", resumed[0] == 0 and drawn(resumed) == drawn(made), resumed)
    again = n("replay", cut)
    expect(f"{kind}: and the record it completes replays", again[0] == 0 and again[1] == resumed[1] and MATCHES in again[2], again)

old = told(work / "draw.wasm.5.record")
del old[0]["inputs"]
older = n("replay", variant("older.record", [old[0], {"exit": 0}]))
expect("an older record is followed, and said not to hold the output", older[0] == 0 and b"What it wrote was not compared" in older[2] and b"matches" not in older[2], older)

record = work / "env.record"
made = n("run", "-e", "GREETING", "--secret", "KEY@example.com", "--record", record, guests / "env.wasm", "GREETING", "KEY", GREETING="hello", KEY="a-value-nobody-sees")
expect("a run with a variable and a secret is recorded", made[0] == 0, made)
again = n("replay", record, GREETING="hello")
expect("its replay is given the stand-in the recorded run had", again[:2] == made[:2], (made, again))
other = n("replay", record, GREETING="goodbye")
expect("with another variable it is refused before it starts", other[0] == 125 and other[1] == b"" and b"environment" in other[2], other)
expect("neither value is in the record", "a-value-nobody-sees" not in record.read_text() and "hello" not in record.read_text(), record.read_text())

server = socket.create_server(("127.0.0.1", 0))
port = server.getsockname()[1]
came = []
threading.Thread(target=lambda: [came.append(server.accept()) for _ in range(9)], daemon=True).start()
record = work / "dial.record"
made = n("run", "--allow-net", f"127.0.0.1:{port}", "--record", record, guests / "dial.wasm", "127.0.0.1", port)
expect("a run that opens a socket is told its record cannot be replayed", made[0] == 0 and b"cannot be replayed" in made[2] and len(came) == 1, made)
again = n("replay", record)
expect("its replay is refused and connects nowhere", again[0] == 125 and b"opened a socket of its own" in again[2] and len(came) == 1, again)
unsaid = variant("unsaid.record", [entry for entry in told(record) if "beyond" not in entry])
again = n("replay", unsaid)
expect("so is one whose record leaves that out", again[0] == 3 and b"left its record" in again[2] and len(came) == 1, again)

shared = work / "shared"
shared.mkdir()
record = work / "mount.record"
made = n("run", "-v", f"{shared}:/data:ro", "--record", record, guests / "hello.wasm")
again = n("replay", record)
expect("a replay says that shared directories are not in the record", made[0] == 0 and again[0] == 0 and b"as they are now" in again[2], (made, again))


def at_a_terminal(*words):
    up, down = pty.openpty()
    child = subprocess.Popen([str(nautra), *map(str, words)], stdin=down, stdout=down, stderr=down, env=env, cwd=work)
    os.close(down)
    os.write(up, b"typed\n\x04")
    said = b""
    try:
        while got := os.read(up, 4096):
            said += got
    except OSError:
        pass
    return child.wait(timeout=60), said


record = work / "typed.record"
code, said = at_a_terminal("run", "-i", "--record", record, guests / "draw.wasm")
again = n("replay", record)
expect("what was typed at a terminal is replayed without one", code == 0 and b"heard 'typed'" in said and again[0] == 0 and b"heard 'typed'" in again[1] and MATCHES in again[2], (said, again))

print(f"{len(failed)} failed" if failed else "all ok")
sys.exit(bool(failed))
