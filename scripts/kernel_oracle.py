#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
import hashlib, io, json, os, pathlib, re, subprocess, sys, tarfile, tempfile, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
nautra = pathlib.Path(sys.argv[1]).resolve()
kernel = pathlib.Path(sys.argv[2]).resolve()
work = pathlib.Path(tempfile.mkdtemp())
home = work / "home"
image = "docker.io/library/alpine:3.22"
busybox_apk = "https://dl-cdn.alpinelinux.org/alpine/v3.22/main/aarch64/busybox-static-1.37.0-r21.apk"
busybox_sha256 = "0abd6363fa000084690b08e3df5500c3ea890a641d6807666c06ad2b0fa60541"
env = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"], "NAUTRA_HOME": str(home), "NAUTRA_LINUX_HELPER": str(HERE.parent / "target/linux")}

cases = [
    ["/bin/echo", "hello", "from", "nautra"],
    ["/bin/cat", "/etc/os-release"],
    ["/bin/cat", "/etc/passwd", "/etc/group"],
    ["/bin/ls", "/"],
    ["/bin/ls", "-a", "/etc/apk"],
    ["/bin/ls", "-lnL", "/lib"],
    ["/bin/ls", "/usr/bin"],
    ["/bin/ls", "-lR", "/etc/apk"],
    ["/bin/ls", "-lL", "/sbin/apk"],
    ["/bin/ls", "/no/such/place"],
    ["/bin/cat", "/etc"],
    ["/usr/bin/env", "-i", "A=1", "B=two words", "/usr/bin/env"],
    ["/bin/uname", "-m"],
    ["/usr/bin/basename", "/a/b/c.txt", ".txt"],
    ["/usr/bin/seq", "3"],
    ["/usr/bin/expr", "6", "*", "7"],
    ["/usr/bin/printf", "%5.2f|%x|%s\\n", "3.14159", "255", "end"],
]

shell = [
    "echo a | cat; echo $?",
    "x=$(echo sub); echo \"got $x\"",
    "sh -c 'exit 7'; echo $?; (exit 3); echo $?",
    "sleep 0 & wait $!; echo $?",
    "for i in 1 2 3; do echo $i; done | tac",
    "cat <<EOF\nhere $((6*7))\nEOF",
    "trap 'echo trapped' USR1; kill -USR1 $$; echo after",
    "sh -c 'kill -TERM $$'; echo $?",
    "false | true; echo $?; set -o pipefail; false | true; echo $?",
    "mkdir /tmp/w && cd /tmp/w && echo one > a && echo two >> a && cat a && wc -l < a && mkdir -p d/e && mv a d/e/b && ls -R d && rm -r d && ls -A",
    "echo x > /etc/hostname; cat /etc/hostname; sed -i s/x/y/ /etc/hostname; cat /etc/hostname",
    "ln -s /etc/os-release /tmp/l; head -1 /tmp/l; touch /tmp/t; chmod 600 /tmp/t; ls -l /tmp/t | cut -c1-10",
    "ls /etc | head -3 | wc -l",
    "echo 'a b c' | awk '{print $2}'",
    "seq 1 100 | sort -rn | head -2",
    "echo hello | tr a-z A-Z",
    "echo 1 2 3 | xargs -n1 echo n",
    "find /etc/apk -type f | sort",
    "i=0; while [ $i -lt 50 ]; do i=$((i+1)); done; echo $i",
    "exit 42",
]
cases += [["/bin/sh", "-c", line] for line in shell]


def fetch_busybox():
    raw = urllib.request.urlopen(busybox_apk, timeout=60).read()
    if hashlib.sha256(raw).hexdigest() != busybox_sha256:
        sys.exit("busybox-static does not have the expected contents")
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as tar:
        data = tar.extractfile("bin/busybox.static").read()
    path = work / "busybox.static"
    path.write_bytes(data)
    return path


def unkernel(args):
    done = subprocess.run([str(nautra), "run", "--linux", image, *args], env=env, capture_output=True, text=True, timeout=600)
    return done.returncode, done.stdout


def layers():
    blobs = home / "store/blobs/sha256"
    index = json.loads((home / "store/index.json").read_text())
    manifest = json.loads((blobs / index["manifests"][0]["digest"][7:]).read_text())
    return [blobs / layer["digest"][7:] for layer in manifest["layers"]]


def ours(args, parts, busybox):
    command = [str(kernel)]
    for part in parts:
        command += ["--layer", str(part)]
    command += ["--file", f"/bin/busybox={busybox}", "--", *args]
    done = subprocess.run(command, capture_output=True, text=True, timeout=600)
    said = re.findall(r"^nautra_kernel: exit (\d+)$", done.stderr, re.M)
    return (int(said[-1]) if said else -1), done.stdout, done.stderr


busybox = fetch_busybox()
code, out = unkernel(["/bin/true"])
if code != 0:
    sys.exit(f"the image did not run on the current path: {code}")
parts = layers()
failed = 0
for args in cases:
    expected = unkernel(args)
    got_code, got_out, got_err = ours(args, parts, busybox)
    same = expected == (got_code, got_out)
    print(("ok   " if same else "FAIL ") + " ".join(args), flush=True)
    if not same:
        failed += 1
        print(f"     unkernel: {expected!r}")
        print(f"     nautra:   {(got_code, got_out)!r}")
        print(f"     stderr:   {got_err[-600:]!r}")
print(f"{len(cases) - failed} of {len(cases)} agree")
sys.exit(1 if failed else 0)
