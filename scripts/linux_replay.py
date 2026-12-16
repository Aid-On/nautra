#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A Linux run recorded and replayed with --record and replay (ADR-0015).

    python3 scripts/linux_replay.py target/nautra [--runs N]

Needs openssl and mirror.gcr.io, for python:3.13-alpine."""
import ast, hashlib, http.server, json, os, pathlib, secrets, shutil, signal, ssl, subprocess, sys, tempfile, threading, time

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


def run(code, *options, way="later run", record=None, replay=None, **env):
    if way == "first run":
        forget()
    words = [str(nautra), "replay", str(replay)] if replay else line(code, *(["--record", str(record)] if record else []), *options)
    return subprocess.run(words, env={**os.environ, "NAUTRA_HOME": str(home), **WAYS[way], **env}, capture_output=True, timeout=900, stdin=subprocess.DEVNULL)


MATCHES = b"nautra: the run matches its record: nothing sent, nothing written\n"


def matched(done):
    return done.returncode, done.stdout, done.stderr.replace(MATCHES, b"") if done.stderr.endswith(MATCHES) else b"it does not say that it matches: " + done.stderr


def seen(done):
    return done.returncode, done.stdout, done.stderr


CLASSES = {
    "input": "clock_time_get random_get net_open net_listen net_accept net_peer net_shut net_send net_recv net_ready net_wait net_close net_trust input input_ready signalled",
    "start": "args_get args_sizes_get environ_get environ_sizes_get",
    "shared directories, through tell and told": "fd_read fd_close fd_prestat_get fd_prestat_dir_name path_open fd_filestat_get path_filestat_get fd_readdir path_create_directory path_remove_directory path_unlink_file path_rename",
    "image": "layer_open layer_size layer_read",
    "output": "fd_write proc_exit exit",
    "audit": "net_refused",
    "engine": "load enter clear drop vacate",
    "record": "slice_ended slice_next tell told_size told shown",
}


def imports(data):
    def number(at):
        value = shift = 0
        while True:
            byte = data[at]
            at += 1
            value |= (byte & 127) << shift
            shift += 7
            if byte < 128:
                return value, at

    at = 8
    while data[at] != 2:
        size, after = number(at + 1)
        at = after + size
    _, at = number(at + 1)
    count, at = number(at)
    names = []
    for _ in range(count):
        for part in range(2):
            size, at = number(at)
            name, at = data[at : at + size].decode(), at + size
        assert data[at] == 0, "the kernel imports something that is not a function"
        _, at = number(at + 1)
        names.append(name)
    return names


known = " ".join(CLASSES.values()).split()
unknown = [name for name in imports((pathlib.Path(__file__).resolve().parent.parent / "native/engine/kernel.wasm").read_bytes()) if name not in known]
expect("what each of the kernel's imports is to a replay has been decided", unknown == [], unknown)
expect("the image runs", run("print(1)").stdout == b"1\n")
tapes = {}
for name, code in {"set order": ORDER, "three threads": THREADS}.items():
    outputs = set()
    for way in WAYS:
        for k in range(runs):
            tape = work / f"{name}-{way}-{k}".replace(" ", "-")
            first = run(code, way=way, record=tape, **TRACED)
            outputs.add(first.stdout)
            tapes[name] = tape
            for again in WAYS:
                second = run(code, way=again, replay=tape, **TRACED)
                expect(f"{name}, recorded by {way}, replayed by {again}: every call, the output and the exit code", seen(first) == matched(second) and first.returncode == (7 if code is ORDER else 0), (first.returncode, second.returncode, second.stderr))
    expect(f"{name}: the recordings differ from one another", len(outputs) > 1, len(outputs))

tape = tapes["set order"]
good = tape.read_bytes()
expect("a record is readable by its owner alone", tape.stat().st_mode & 0o777 == 0o600, oct(tape.stat().st_mode))
again = run(ORDER, record=tape)
expect("a record is never written over", again.returncode == 125 and tape.read_bytes() == good, seen(again))
quiet = run(ORDER, replay=tape)
expect("a traced record replays untraced", quiet.returncode == 7 and quiet.stderr.startswith(b"{") and quiet.stderr.count(b"\n") == 2, seen(quiet))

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
    done = run(ORDER, replay=hurt)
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


def resealed(data):
    return data + hashlib.sha256(data).digest()


def without_a_slice(data):
    at = data.index(b"\n") + 1
    while data[at] != 3:
        if data[at] == 1:
            at, _ = number(data, at + 2)
        elif data[at] == 4:
            at, _ = number(data, at + 2)
            at, length = number(data, at)
            at += length
        else:
            at, length = number(data, at + 1)
            at += length
    end, _ = number(data, at + 1)
    end, _ = number(data, end)
    return data[:at] + data[end:]


body = good[:-32]
for name, data in {"a slice end": without_a_slice(body), "the output's digest": body[:-96] + bytes([body[-96] ^ 1]) + body[-95:]}.items():
    hurt.write_bytes(resealed(data))
    done = run(ORDER, replay=hurt)
    expect(f"a record made again without {name} ends with exit code 3", done.returncode == 3 and b"the run left its record" in done.stderr and b"backtrace" not in done.stderr, seen(done))

head, rest = body.split(b"\n", 1)
header = json.loads(head)
at = header["run"].index(IMAGE)
for name, changed in {
    "command": {"run": header["run"][:-1] + ["print(1)"]},
    "environment": {"run": ["-e", "A=1"] + header["run"]},
    "memory": {"run": ["-m", "512m"] + header["run"]},
    "image": {"run": header["run"][:at] + ["mirror.gcr.io/library/python:3.12-alpine"] + header["run"][at + 1 :]},
    "kernel": {"kernel": "0" * 64},
    "kind of processor": {"processor": "another"},
    "format": {"record": 3},
}.items():
    hurt.write_bytes(resealed(json.dumps({**header, **changed}).encode() + b"\n" + rest))
    done = run(ORDER, replay=hurt)
    expect(f"a record is refused with another {name}", done.returncode == 125 and done.stdout == b"" and (b"it was made with another" in done.stderr or name == "format"), seen(done))

told = subprocess.run([str(nautra), "inspect", str(tape)], capture_output=True, text=True).stdout
expect("inspect says what a record is", "finished, exit code 7" in told and header["kernel"] in told and IMAGE in told, told)
hurt.write_bytes(good[:-1])
told = subprocess.run([str(nautra), "inspect", str(hurt)], capture_output=True, text=True).stdout
expect("inspect says that a record is not whole", "not whole" in told, told)
done = subprocess.run([str(nautra), "run", "--resume", str(tape)], capture_output=True, text=True, env={**os.environ, "NAUTRA_HOME": str(home)})
expect("a Linux run is not resumed", done.returncode == 125 and "cannot be resumed yet" in done.stderr, (done.returncode, done.stderr))
warm = run(ORDER, "--warm", record=work / "warm")
expect("a run with --warm is not recorded", warm.returncode == 125 and b"--warm" in warm.stderr and not (work / "warm").exists(), seen(warm))

for name, options in {"a published port": ["-p", "127.0.0.1:18080:80"]}.items():
    none = work / "none"
    done = run(ORDER, *options, record=none)
    expect(f"a run with {name} is not recorded", done.returncode == 125 and b"a record cannot replay" in done.stderr and not none.exists(), seen(done))


def recorded(name, code, *options, feed=None, env=None, before_replay=None):
    tape = work / f"tape-{name}".replace(" ", "-")
    going = subprocess.Popen(line(code, "--record", str(tape), *options), env={**os.environ, **TRACED, "NAUTRA_HOME": str(home), **(env or {})}, stdin=subprocess.PIPE if feed else subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=open(work / "said", "wb"))
    first = feed(going) if feed else b""
    out, _ = going.communicate(timeout=300)
    out, err = first + out, (work / "said").read_bytes()
    expect(f"{name}: the recorded run ends well", going.returncode == 0, (going.returncode, out, err))
    if before_replay:
        before_replay()
    for way in WAYS:
        again = run(code, *options, way=way, replay=tape, **TRACED, **(env or {}))
        expect(f"{name}, replayed by {way}: every call, the output and the exit code", matched(again) == (going.returncode, out, err), (again.returncode, again.stdout, again.stderr))
    return out, tape


def typed(going):
    for k in range(20):
        going.stdin.write(f"line {k} {secrets.token_hex(4)}\n".encode())
        going.stdin.flush()
        time.sleep(0.01 * (k % 4))
    return b""


out, _ = recorded("standard input", "import select, sys, os\nseen = waited = 0\nwhile True:\n    if not select.select([0], [], [], 0.003)[0]: waited += 1; continue\n    got = os.read(0, 11)\n    if not got: break\n    seen += 1; print(got)\nprint(seen, waited)", "-i", feed=typed)
came = b"".join(ast.literal_eval(piece) for piece in out.decode().split("\n") if piece.startswith("b"))
expect("standard input: what was typed came in", [text.split()[1] for text in came.decode().splitlines()] == [str(k) for k in range(20)], out)


def signalled(going):
    first = going.stdout.readline()
    for sent in (signal.SIGUSR1, signal.SIGHUP, signal.SIGTERM):
        time.sleep(0.2)
        going.send_signal(sent)
    return first


out, _ = recorded("signals", "import signal, sys\ncount = 0\ngot = []\nfor n in (signal.SIGUSR1, signal.SIGHUP, signal.SIGTERM): signal.signal(n, lambda n, f: got.append((n, count)))\nprint('up', flush=True)\nwhile len(got) < 3: count += 1\nprint(got, count)", feed=signalled)
expect("signals: all three came in", out.count(b"), (") == 2, out)

shared = work / "shared"
(shared / "deep").mkdir(parents=True)
(shared / "note").write_text("as it was")
(shared / "deep/data").write_bytes(os.urandom(70000))
(shared / "old").write_text("to go")
CHANGES = "import hashlib, os\nos.chdir('/work')\nprint(sorted(os.listdir()), open('note').read(), hashlib.sha256(open('deep/data', 'rb').read()).hexdigest())\nopen('made', 'w').write('new ' + os.urandom(4).hex())\nos.mkdir('dir'); open('dir/in', 'w').write('in'); os.rename('note', 'renamed'); os.remove('old')"


def changed_since():
    expect("a shared directory: the recorded run changed it", sorted(p.name for p in shared.iterdir()) == ["deep", "dir", "made", "renamed"], list(shared.iterdir()))
    shutil.rmtree(shared)
    shared.mkdir()
    (shared / "note").write_text("something else now")


recorded("a shared directory", CHANGES, "-v", f"{shared}:/work", before_replay=changed_since)
expect("a shared directory: the replay changed nothing", [(p.name, p.read_text()) for p in shared.iterdir()] == [("note", "something else now")], list(shared.iterdir()))


def sh(*args):
    subprocess.run([str(a) for a in args], cwd=work, check=True, capture_output=True)


key = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes"]
sh("openssl", "req", "-x509", *key, "-keyout", "ca.key", "-out", "ca.pem", "-days", "2", "-subj", "/CN=test", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign")
(work / "api.ext").write_text("subjectAltName=DNS:api.test\nextendedKeyUsage=serverAuth\n")
sh("openssl", "req", *key, "-keyout", "api.key", "-out", "api.csr", "-subj", "/CN=api.test")
sh("openssl", "x509", "-req", "-in", "api.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial", "-days", "2", "-extfile", "api.ext", "-out", "api.pem")
real = "zq" + secrets.token_hex(16)
asked = []


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        asked.append(self.headers.get("Authorization"))
        said = f"{self.path} {secrets.token_hex(8)} {self.headers.get('Authorization')} ".encode() + b"x" * 50000
        self.send_response(200)
        self.send_header("Content-Length", str(len(said)))
        self.end_headers()
        for k in range(0, len(said), 9000):
            self.wfile.write(said[k : k + 9000])
            time.sleep(0.002)

    def log_message(self, *_):
        pass


listening = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(work / "api.pem", work / "api.key")
listening.socket = context.wrap_socket(listening.socket, server_side=True)
threading.Thread(target=listening.serve_forever, daemon=True).start()
net = {"NAUTRA_TEST_RESOLVE": "api.test=127.0.0.1", "NAUTRA_TEST_ROOT": str(work / "ca.pem"), "API_KEY": real}
GRANTS = ["--secret", f"API_KEY@api.test:{listening.server_port}", "--allow-net", f"127.0.0.0/8:{listening.server_port}"]
FETCH = f"""
import hashlib, os, threading, urllib.request
def get(k):
    ask = urllib.request.Request(f"https://api.test:{listening.server_port}/{{k}}", headers={{"Authorization": "Bearer " + os.environ["API_KEY"]}})
    got = urllib.request.urlopen(ask).read()
    print(got[:90], len(got), hashlib.sha256(got).hexdigest(), flush=True)
all = [threading.Thread(target=get, args=(k,)) for k in range(3)]
[t.start() for t in all]; [t.join() for t in all]
"""


def gone():
    expect("a network: the server was given the real key", asked == [f"Bearer {real}"] * 3, asked)
    listening.shutdown()
    listening.server_close()


out, tape = recorded("a network", FETCH, *GRANTS, env=net, before_replay=gone)
expect("a network: the replay sent nothing", len(asked) == 3, asked)
expect("a network: the record and the output do not hold the key", real.encode() not in tape.read_bytes() and real.encode() not in out and out.count(b"50") >= 3, out)
other = run(FETCH, replay=tape, **{k: v for k, v in net.items() if k != "API_KEY"})
expect("a network: no key is needed to replay", matched(other)[:2] == (0, out), seen(other))

audit = work / "refused.jsonl"
REFUSED = "import socket\ntry: socket.create_connection(('192.0.2.1', 9), 5)\nexcept OSError as error: print('refused', error.errno)"
made = run(REFUSED, "--audit", str(audit), record=work / "refused")
said = audit.read_text()
again = run(REFUSED, replay=work / "refused")
expect("a refused connection: it is in the audit when recorded", made.stdout.startswith(b"refused") and "192.0.2.1" in said, (seen(made), said))
expect("a refused connection: the replay is refused the same and adds nothing to the audit", matched(again)[:2] == (0, made.stdout) and audit.read_text() == said, (seen(again), audit.read_text()))


def stopped(name, *options, after=None):
    part = work / name
    begun = subprocess.Popen(line("import time\nprint('up', flush=True)\ntime.sleep(60)", "--record", str(part), *options), env={**os.environ, "NAUTRA_HOME": str(home)}, stdout=subprocess.PIPE, stderr=subprocess.PIPE, stdin=subprocess.DEVNULL)
    begun.stdout.readline()
    if after:
        begun.send_signal(after)
    _, said = begun.communicate(timeout=120)
    if after != signal.SIGKILL:
        expect(f"a run stopped by {name} says its record is not whole", b"cannot be replayed" in said, said)
    done = run("import time\nprint('up', flush=True)\ntime.sleep(60)", *options, replay=part)
    expect(f"the record of a run stopped by {name} is refused", done.returncode == 125 and done.stdout == b"", seen(done))


stopped("being killed", after=signal.SIGKILL)
stopped("a deadline", "--timeout", "8s")

sys.exit(f"{len(failed)} failed" if failed else 0)
