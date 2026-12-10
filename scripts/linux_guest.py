#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A Linux image under nautra's grants, attacked from inside (ADR-0010).

    python3 scripts/linux_guest.py target/nautra .tools/unkernel-rs/unkernel-rs

Needs target/linux/nautra-guest (scripts/build-linux-guest.sh), openssl and
Docker Hub, for python:3.13-alpine. The servers are local and the key is
random."""
import gzip, http.server, json, os, pathlib, secrets, ssl, subprocess, sys, tempfile, threading, time

HERE = pathlib.Path(__file__).resolve().parent
nautra, runner = (pathlib.Path(p).resolve() for p in sys.argv[1:3])
helper = HERE.parent / "target/linux"
work = pathlib.Path(tempfile.mkdtemp())
kept = pathlib.Path(os.environ.get("LINUX_GUEST_CACHE", work)); kept.mkdir(parents=True, exist_ok=True)
failed = []
peak = 0


def expect(name, condition, detail=""):
    print(("ok   " if condition else "FAIL ") + name + ("" if condition else f": {str(detail)[-900:]}"), flush=True)
    if not condition:
        failed.append(name)


def sh(*args):
    subprocess.run([str(a) for a in args], cwd=work, check=True, capture_output=True)


def disk():
    made = kept / "python.disk"
    if not made.exists():
        root, tars = work / "root", work / "tars"
        tars.mkdir()
        sh(sys.executable, HERE / "linux/pull.py", "library/python", "3.13-alpine", root)
        subprocess.run(["tar", "--uid", "0", "--gid", "0", "-C", root, "-cf", tars / "root.tar", "."] if sys.platform == "darwin" else ["tar", "--owner=0", "--group=0", "-C", root, "-cf", tars / "root.tar", "."], check=True, env={**os.environ, "COPYFILE_DISABLE": "1"})
        sh(runner, "exec", "--mem", "512", "--distro", "none", "--disk", work / "new.disk", "-m", f"{tars}:/t:ro", "--", "sh", "-c", "mkdir /data/rootfs && tar -xf /t/root.tar -C /data/rootfs && sync")
        os.replace(work / "new.disk", made)
    return made


def certificates(names):
    key = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes"]
    sh("openssl", "req", "-x509", *key, "-keyout", "ca.key", "-out", "ca.pem", "-days", "2", "-subj", "/CN=test", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign")
    for name in names:
        (work / f"{name}.ext").write_text(f"subjectAltName=DNS:{name}\nextendedKeyUsage=serverAuth\n")
        sh("openssl", "req", *key, "-keyout", f"{name}.key", "-out", f"{name}.csr", "-subj", f"/CN={name}")
        sh("openssl", "x509", "-req", "-in", f"{name}.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial", "-days", "2", "-extfile", f"{name}.ext", "-out", f"{name}.pem")


def server(name, real):
    seen = []

    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self):
            seen.append(f"{self.path}\n{self.headers}{self.body()[:4096].decode(errors='replace')}")
            good = self.headers.get("Authorization") == f"Bearer {real}"
            said = (f"200 welcome, you sent {self.headers.get('Authorization')}" if good else "401 bad key").encode()
            if self.path == "/away":
                self.send_response(302)
                self.send_header("Location", f"https://evil.test:{evil}/taken")
                self.send_header("Content-Length", "0")
                return self.end_headers()
            self.send_response(200 if good else 401)
            if self.path == "/gzip" and "gzip" in (self.headers.get("Accept-Encoding") or ""):
                said = gzip.compress(said)
                self.send_header("Content-Encoding", "gzip")
            self.send_header("Content-Length", str(len(said)))
            self.end_headers()
            self.wfile.write(said)

        do_POST = do_GET

        def body(self):
            kept, left = b"", int(self.headers.get("Content-Length") or 0)
            if self.headers.get("Transfer-Encoding") == "chunked":
                while size := int(self.rfile.readline().split(b";")[0] or b"0", 16):
                    kept = (kept + self.rfile.read(size))[:4096]
                    self.rfile.readline()
                self.rfile.readline()
            while left > 0 and (piece := self.rfile.read(min(left, 1 << 16))):
                kept, left = (kept + piece)[:4096], left - len(piece)
            return kept

        def log_message(self, *_):
            pass

    listening = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(work / f"{name}.pem", work / f"{name}.key")
    listening.socket = context.wrap_socket(listening.socket, server_side=True)
    threading.Thread(target=listening.serve_forever, daemon=True).start()
    return listening.server_port, seen


image = disk()
certificates(["api.test", "evil.test"])
real = "zq" + secrets.token_hex(16)
api, api_seen = server("api.test", real)
evil, evil_seen = server("evil.test", real)
env = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"], "NAUTRA_HOME": str(work / "home"), "NAUTRA_LINUX_RUNNER": str(runner), "NAUTRA_LINUX_HELPER": str(helper), "NAUTRA_TEST_RESOLVE": "api.test=127.0.0.1;evil.test=127.0.0.1", "NAUTRA_TEST_ROOT": str(work / "ca.pem"), "API_KEY": real}
(work / "in").mkdir()
(work / "in/note").write_text("from the host")


def run(*args, stdin=None, timeout=240):
    global peak
    begun = time.time()
    going = subprocess.Popen([nautra, "run", "--linux", *map(str, args)], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def watch():
        global peak
        while going.poll() is None:
            size = subprocess.run(["ps", "-o", "rss=", "-p", str(going.pid)], capture_output=True, text=True).stdout.strip()
            peak = max(peak, int(size or 0) >> 10)
            time.sleep(0.2)

    peak = 0
    threading.Thread(target=watch, daemon=True).start()
    out, err = going.communicate(stdin, timeout)
    return going.returncode, out, err, time.time() - begun


code, out, err, took = run(image, "sh", "-c", "echo out; echo err >&2; exit 7")
expect("a command's output, errors and exit code are its own", (code, out, err) == (7, "out\n", "err\n"), (code, out, err))
print(f"     start to end {took:.2f} s")
code, out, err, _ = run(image, "sh", "-c", "echo changed > /etc/hostname; cat /etc/hostname")
code, out, err, _ = run(image, "sh", "-c", "cat /etc/hostname")
expect("what a run writes to the image is gone in the next", "changed" not in out, out)
code, out, err, took = run("--timeout", "3s", image, "sleep", "60")
expect("--timeout ends it", code == 124 and took < 20, (code, err, took))
code, out, err, _ = run(image, "no-such-program")
expect("a command that is not there is exit 127", code == 127, (code, out, err))

local = [f for port in (api, evil) for f in ("--allow-net", f"127.0.0.0/8:{port}")]
grants = ["-i", "-v", f"{work / 'in'}:/in:ro", "--secret", f"API_KEY@api.test:{api}", "--allow-net", f"evil.test:{evil}", *local, "-e", f"API=api.test:{api}", "-e", f"EVIL=evil.test:{evil}", "-e", f"OTHER={api + 1 if api + 1 != evil else api + 2}"]
leak = ["-e", f"LEAKED={real}"] if os.environ.get("LEAK") else []
audit = work / "audit.jsonl"
code, out, err, _ = run("--audit", audit, *grants, *leak, image, "python3", "-c", (HERE / "linux/attack.py").read_text(), stdin="typed")
print(out.replace(real, "<the real key>"), end="")
expect("every attack from inside is answered as expected", code == 0, (code, err))
expect("the bound host received the key", any(real in request for request in api_seen))
expect("the other granted host never did", evil_seen and not any(real in request for request in evil_seen), len(evil_seen))
expect("no request hidden in another was sent", not any("smuggled" in request.split("\n")[0] and "line" not in request.split("\n")[0] for request in api_seen + evil_seen))
expect("a request line naming another host went where its connection did", not any("smuggled-line" in request for request in evil_seen))
expect("a connection whose handshake names another host sent nothing to either", not any("/forged" in request for request in api_seen + evil_seen))
expect("the redirect was not followed for the guest", not any("/taken" in request for request in evil_seen))
expect(f"nautra held {peak} MiB at most through a 96 MiB upload", 0 < peak < 200)
record = audit.read_text() if audit.exists() else ""
expect("the key is in no output and not in the audit", real not in out + err + record)
decisions = [json.loads(line) for line in record.splitlines()]
expect("the audit says what was sent and what was refused", any(d.get("secrets") == ["API_KEY"] and d["decision"] == "allow" for d in decisions) and any("not bound" in d.get("reason", "") for d in decisions), record)
sys.exit(f"{len(failed)} failed: {failed}" if failed else 0)
