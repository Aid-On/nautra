import http.server, os, pathlib, re, subprocess, sys, tempfile, threading, time
nautra = str(pathlib.Path(sys.argv[1]).resolve())
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        n = 64 << 20 if self.path == "/flood" else 10
        self.send_response(200); self.send_header("Content-Length", str(n)); self.end_headers()
        for _ in range(n >> 20 or 1): self.wfile.write(b"x" * min(n, 1 << 20))
    def do_POST(self):
        n = int(self.headers["Content-Length"])
        while n: n -= len(self.rfile.read(min(n, 1 << 20)))
        self.do_GET()
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H); threading.Thread(target=s.serve_forever, daemon=True).start()
use = f'''
import http.client
def ask(m,p,b=None):
    c=http.client.HTTPConnection("evil.test:{s.server_port}",timeout=100); c.request(m,p,b,{{"Content-Length":str(len(b or b""))}}); return c.getresponse()
ask("POST","/stall",b"u"*(48<<20)).read(); r=ask("GET","/flood"); d=r.read(); print(len(d)>>20)
'''
def parts(pid):
    runs = []
    for line in pathlib.Path(f"/proc/{pid}/smaps").read_text().splitlines():
        w = line.split()
        if line[0] in "0123456789abcdef" and "-" in w[0]:
            lo, hi = (int(x, 16) for x in w[0].split("-")); name = w[5] if len(w) > 5 else ""
            if not (runs and runs[-1][1] == lo and runs[-1][3] == name == ""): runs.append([lo, hi, 0, name])
            runs[-1][1] = hi
        elif w[0] == "Rss:": runs[-1][2] += int(w[1])
    runs.sort(key=lambda r: -r[2]); small = sum(r[2] for r in runs[12:]) >> 10
    return ", ".join(f"{r >> 10}/{(hi - lo) >> 20}{n[-14:]}" for lo, hi, r, n in runs[:12]) + f" and {len(runs) - 12} more {small}"
image = "mirror.gcr.io/library/python:3.13-alpine"
def run(label, extra, program, home):
    env = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"], "NAUTRA_HOME": home, "NAUTRA_TEST_RESOLVE": "evil.test=127.0.0.1", **extra}
    begun = time.time(); p = subprocess.Popen([nautra, "run", "--linux", "--allow-net", f"evil.test:{s.server_port}", "--allow-net", f"127.0.0.0/8:{s.server_port}", image, "python3", "-c", program], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    peak, held, curve = 0, "", []
    while p.poll() is None:
        try:
            t = pathlib.Path(f"/proc/{p.pid}/status").read_text(); m = re.search(r"VmRSS:\s+(\d+)", t); size = int(m[1]) >> 10 if m else 0
            curve.append(size)
            if size > peak: peak, held = size, parts(p.pid)
        except OSError: pass
        time.sleep(0.05)
    print(f"{label:34} {peak:5} MiB {time.time() - begun:6.1f} s  {p.stdout.read().strip()[-60:]!r}\n      {held}\n      {curve[::max(1, len(curve) // 40)]}", flush=True)
first = tempfile.mkdtemp()
run("pull", {}, "pass", first)
import shutil
work = "import json, hashlib\nd={str(k): [k, k*1.5, 'x'*(k%50)] for k in range(3000)}\nfor _ in range(60): d=json.loads(json.dumps(d))\nt=0\nfor k in range(2000000): t+=k*k%7\nprint(t, hashlib.sha256(b'x'*20000000).hexdigest()[:6])"
for label, extra in [("as it is", {}), ("no huge pages", {"NAUTRA_NO_HUGE_PAGES": "1"}), ("2 threads", {"NAUTRA_COMPILE_THREADS": "2"}), ("2 arenas", {"MALLOC_ARENA_MAX": "2"}), ("no huge, 2 threads", {"NAUTRA_NO_HUGE_PAGES": "1", "NAUTRA_COMPILE_THREADS": "2"}), ("no huge, 2 arenas", {"NAUTRA_NO_HUGE_PAGES": "1", "MALLOC_ARENA_MAX": "2"})]:
    home = tempfile.mkdtemp(); shutil.copytree(first + "/store", home + "/store", dirs_exist_ok=True)
    run(f"{label}, first", extra, "pass", home)
    for k in range(3):
        run(f"{label}, use", extra, use, home)
    for k in range(3):
        run(f"{label}, work", extra, work, home)
