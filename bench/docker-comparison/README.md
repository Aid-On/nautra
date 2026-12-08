# Nautra against containers and wasmtime, each request in a fresh isolated run

How many requests a second, how fast, and how much memory, when every request runs in a sandbox of its own: Nautra's `[invoke]` (a fresh wasm instance per request) against `wasmtime serve` (the same engine, a fresh instance per request), `crun` and `runc` called directly (a fresh container per request, no daemon), `docker run --rm`, and `docker exec` into one warm container. Every runner runs a program built from the same Almide source. [日本語](README.ja.md)

## Results

Measured on 2026-12-08 on two Google Cloud VMs: t2a-standard-8 (Ampere Altra, 8 Arm cores) and n2-standard-8 (Xeon 2.8 GHz, 8 vCPUs), both with 32 GB, Ubuntu 24.04 and kernel 7.0. Nautra is main at e5eff77 (#21 to #25). wasmtime 49.0.4 is the release that Nautra embeds; crun 1.14.1, runc 1.3.4 and Docker 29.1.3 are Ubuntu's packages. The guests are built with Almide 0.70.0, the release this benchmark already used: the wasm compute fix (almide #5069) is on Almide's develop branch and not in a release yet, so it is not in these numbers.

Every value is the median of 5 repetitions, with the lowest and highest in brackets. Throughput was measured at 1, 2, 4, 8, 16 and 32 requests at a time; the table gives each runner's best concurrency.

### Requests a second, each request a fresh isolated run

`echo` answers a 3-byte body with one line. `hash` returns the SHA-256 of a 64 KiB body, computed in the guest.

| Runner | Arm, echo | Arm, hash | Intel, echo | Intel, hash |
| --- | --- | --- | --- | --- |
| Nautra `[invoke]` | **4,587** (4,428..4,736), c=8 | **2,366** (2,336..2,400), c=8 | **4,256** (4,003..4,533), c=4 | **1,637** (1,564..1,683), c=16 |
| `wasmtime serve`, a fresh instance per request | 13,579 (13,132..13,931), c=16 | 4,431 (4,120..4,442), c=32 | 15,891 (14,819..16,402), c=32 | 2,976 (2,881..3,028), c=8 |
| `crun run`, a fresh container per request | 675 (643..690), c=16 | 626 (590..639), c=16 | 565 (540..576), c=16 | 496 (444..531), c=16 |
| `runc run`, a fresh container per request | 248 (236..252), c=16 | 240 (234..249), c=16 | 189 (180..194), c=16 | 184 (170..192), c=16 |
| `docker run --rm -i --network none` | 4 (3..5), c=2 | 4 (3..4), c=2 | 4 (4..4), c=2 | 4 (3..4), c=1 |
| `docker exec` into one warm container (not isolated per request) | 130 (127..132), c=32 | 124 (121..128), c=32 | 78 (77..79), c=32 | 77 (69..79), c=16 |

### Latency of one request at a time (p50 / p99, ms)

| Runner | Arm, echo | Arm, hash | Intel, echo | Intel, hash |
| --- | --- | --- | --- | --- |
| Nautra `[invoke]` | 0.5 (0.5..0.5) / 0.6 (0.6..0.6) | 2.1 (2.0..2.1) / 2.2 (2.2..2.3) | 0.5 (0.5..0.5) / 0.8 (0.8..0.9) | 2.2 (2.2..2.4) / 2.7 (2.5..3.1) |
| `wasmtime serve`, fresh | 0.3 (0.3..0.3) / 0.4 (0.4..0.4) | 1.4 (1.4..1.4) / 1.5 (1.5..1.6) | 0.3 (0.3..0.4) / 0.5 (0.4..0.7) | 1.5 (1.5..1.7) / 1.9 (1.7..2.3) |
| `crun run` | 6.5 (6.2..6.6) / 7.9 (7.4..19.0) | 7.1 (7.1..7.4) / 8.6 (8.4..12.7) | 7.8 (7.4..8.8) / 9.4 (9.1..12.6) | 8.5 (8.2..8.8) / 10.4 (9.4..20.7) |
| `runc run` | 24.4 (23.9..24.9) / 34.8 (31.5..36.0) | 24.8 (24.6..25.7) / 34.4 (32.1..36.2) | 24.4 (23.6..25.6) / 31.4 (27.0..35.2) | 24.8 (24.2..26.2) / 31.6 (29.0..34.3) |
| `docker run` | 286 (280..304) / 351 (332..395) | 312 (304..324) / 383 (359..434) | 249 (236..264) / 342 (339..390) | 285 (260..302) / 407 (388..425) |
| `docker exec` (not isolated) | 44.9 (44.7..45.7) / 51.8 (50.6..57.2) | 46.0 (45.1..46.4) / 55.3 (51.8..57.9) | 62.9 (60.5..65.1) / 74.3 (66.3..88.0) | 63.0 (60.6..64.7) / 73.0 (65.0..86.1) |

The latency at each runner's best concurrency is in `summary.md` in each results folder.

### Start, memory and compute

| | Arm | Intel |
| --- | --- | --- |
| **Start, print one line, exit (ms)** | | |
| Nautra `run` | 12.9 (12.0..13.4) | 7.0 (6.8..7.4) |
| `wasmtime run` | 14.0 (14.0..14.2) | 5.4 (5.4..5.7) |
| `wasmtime run`, precompiled `.cwasm` | 12.8 (12.1..13.0) | 5.0 (4.9..5.3) |
| `crun run` | 6.3 (6.3..6.4) | 7.7 (7.3..8.0) |
| `runc run` | 24.3 (23.6..24.6) | 23.9 (23.5..25.5) |
| `docker run --rm --network none` | 268 (266..273) | 248 (241..270) |
| native binary, no sandbox | 0.3 (0.3..0.4) | 0.3 (0.3..0.4) |
| **50 idle instances held open at once: VM memory used (MiB)** | | |
| Nautra `run -i` | +199 (+143..+206) | +225 (+194..+265) |
| `wasmtime run` | +87 (+44..+111) | +126 (+124..+149) |
| `crun run` | +11 (+3..+16) | +8 (-12..+19) |
| `runc run` | +176 (+152..+238) | +143 (+126..+202) |
| `docker run -d` | +219 (+151..+241) | +196 (+112..+250) |
| **Server memory, idle / peak after the whole sweep (MiB)** | | |
| Nautra `[invoke]`, echo / hash | 18 / 28, 18 / 72 | 22 / 32, 23 / 83 |
| `wasmtime serve`, fresh, echo / hash | 19 / 22, 19 / 38 | 36 / 40, 37 / 55 |
| **xorshift64, 300 million rounds (s)** | | |
| Nautra `run` | 1.37 (1.37..1.37) | 1.63 (1.62..1.63) |
| `wasmtime run` | 1.37 (1.37..1.38) | 1.63 (1.62..1.63) |
| native binary | 0.30 (0.30..0.30) | 0.54 (0.54..0.54) |

### What the numbers say

- **Against containers, Nautra holds.** With a fresh sandbox per request, Nautra serves 6.8 times as many requests a second as `crun` on Arm (4,587 against 675) and 7.5 times on Intel (4,256 against 565). Comparing Nautra's lowest repetition with crun's highest, it is still 6.4 and 6.9 times. With the 64 KiB hash the lead is 3.8 times on Arm and 3.3 times on Intel. One request at a time answers in 0.5 ms against crun's 6.5 to 7.8 ms. `docker run` manages 4 requests a second at any concurrency, about 1,000 times fewer.
- **Against wasmtime serve, Nautra loses.** With the same engine and a fresh instance per request, `wasmtime serve` serves 3.0 times as many echo requests as Nautra on Arm (13,579 against 4,587) and 3.7 times on Intel (15,891 against 4,256); with hash, 1.9 and 1.8 times. One request at a time it is 0.3 ms against Nautra's 0.5 ms. Nautra's `[invoke]` stops scaling after 4 to 8 requests at a time: at 32 at a time it used 3.4 to 3.5 cores and wasmtime 5.6 to 7.1 (`cpu-use.txt`), and Nautra spends more CPU on each request. The guests also differ: `[invoke]` runs a command-line module that reads stdin, `wasmtime serve` a WASI 0.3 HTTP component.
- **Start is not a win over a direct container runtime.** `crun` starts a container in 6.3 ms on Arm, half of Nautra's 12.9 ms. On Intel, Nautra (7.0 ms) is a little ahead of crun (7.7 ms) and behind wasmtime (5.4 ms). Nautra starts 20 to 35 times faster than `docker run`, but that comparison is against the slowest way to start a container.
- **Memory per idle instance is not a win either.** 50 waiting Nautra processes take about +200 MiB; 50 crun containers take about +10 MiB, which is within the noise of the measurement. Nautra also takes about twice as much as `wasmtime run`. It is level with `docker run` and `runc`, whose Go processes are what cost memory.
- **Compute is the engine's, and the same as wasmtime's.** Nautra and `wasmtime run` take the same time for xorshift64, and both take 4.6 times as long as the native binary on Arm and 3.0 times on Intel. The cause is in the wasm Almide 0.70 produces; the fix (almide #5069) is not released yet.

### Instances kept for more than one request

`wasmtime serve` keeps an instance of a WASI 0.3 component for up to 128 requests by default, and Nautra's `run -p` keeps one instance for every request. These do not give each request a fresh instance, so they are a different comparison. Both run the same component:

| Runner | Arm, echo | Arm, hash | Intel, echo | Intel, hash |
| --- | --- | --- | --- | --- |
| Nautra `run -p` | 63,255 (61,626..64,920), c=32 | 7,247 (6,980..7,332), c=16 | 65,382 (62,649..67,841), c=32 | 3,949 (3,838..4,125), c=16 |
| `wasmtime serve`, default reuse | 50,279 (49,601..54,051), c=32 | 7,009 (6,959..7,079), c=32 | 50,656 (48,605..52,536), c=32 | 3,910 (3,859..3,997), c=32 |

## What is compared

- **The same source.** Each program in `src/` is built as wasm for Nautra and `wasmtime run`, and as a static Linux binary (musl) in a `FROM scratch` image for the containers. `web_echo.almd` and `web_hash.almd` are the same two programs as `wasi:http` handlers (WASI 0.3 components), because `wasmtime serve` takes only HTTP components. `hash` computes SHA-256 with Almide's `hash` module, compiled into the guest.
- **The containers.** crun and runc are called directly on an OCI bundle unpacked from the same `FROM scratch` image that `docker run` uses, with a read-only root and the default namespaces of `crun spec` (its own network namespace with no network, as `--network none`). Each request is `crun run` or `runc run` with a new name, the body on stdin. `docker run` is given `--network none` as well, its faster setting. `docker exec` shares one container across every request: it is the floor for Docker when isolation between requests is given up, not the same thing.
- **Nautra.** `[invoke]` (`invoke.toml`) runs `echo.wasm` or `hash.wasm` once per POST, with the body on stdin, a 32 MiB memory limit and a 25 s timeout; wasmtime serve runs with no limits.
- **Load.** HTTP runners are driven by wrk with keep-alive connections, one connection per request in flight, 5 s per point. A Python client tops out below what `wasmtime serve` can do, so it would measure itself. Container runners are driven by Python, which starts one process per request from a pool of C threads, as a server that starts a container per request would; at least 30 requests per point, and 8 per thread for crun and runc. The load generator runs on the same 8 cores as the runner.
- **Repetitions.** Every throughput point, start time and density round was run 5 times; the repetitions of one point are spread across the whole run, not taken back to back.
- **Run on the VM itself, as root**, so that crun and runc can be called without a daemon.

## What it does not say

- **The isolation differs.** The containers share the Linux kernel and are separated with namespaces and cgroups; Nautra is a wasm sandbox that reaches nothing it was not granted. A container runs anything; Nautra runs only wasm.
- **wrk ended some connections with a request in flight** at the end of a 5 s run; wasmtime serve logged these (up to 69 in the 30 runs of one sweep). wrk counted no errors and no responses other than 200.
- **The Intel build of Nautra was cross-compiled** on Arm, with clang for its C parts, not built the way the release is.
- **Not measured on a hosted platform.**

## Running it

```
$ rustup target add aarch64-unknown-linux-musl
$ PROBE=<pqc-litmus>/api/src/main.almd ./build.sh   # PROBE is optional
$ ./run.sh results                                  # the earlier comparison with Docker
```

For the comparison with every runner, on the VM: install `crun runc hyperfine wrk` from Ubuntu and wasmtime from its release, put `out/` at `/w` and `nautra` and `wasmtime` on PATH, load the `nb-*:native` images, then run `sudo bash /w/baselines.sh results` (`REPS`, `SECS` and `CS` change the repetitions, the seconds per point and the concurrencies). `python3 summarize.py results` prints the tables. On x86-64, set `TARGET=x86_64-unknown-linux-musl` for `build.sh`. To measure a build of a branch, give its Linux binary as `NAUTRA_BINARY=path/to/nautra`.

## The recorded runs

| Folder | Machine | Nautra |
| --- | --- | --- |
| `results-gce-arm-baselines/` | GCE t2a-standard-8 | main at e5eff77, against wasmtime, crun, runc and Docker |
| `results-gce-intel-baselines/` | GCE n2-standard-8 | main at e5eff77, against wasmtime, crun, runc and Docker |
| `results-gce-arm-pr21-pr22/` | GCE t2a-standard-8 | main with #21 and #22, against Docker |
| `results-gce-arm-0.3.0/` | GCE t2a-standard-8 | 0.3.0, against Docker |
| `results-gce-intel-0.3.0/` | GCE n2-standard-8 | 0.3.0, against Docker |
| `results-gce-arm-thp/` | GCE t2a-standard-8 | main against #22, and the settings tried for #22 |
| `results-mac-0.3.0/` | Docker Desktop, M4 Pro | 0.3.0, and #21 before and after (`beforeafter.txt`) |

## Earlier: Nautra against Docker only

On t2a-standard-8, 2026-12-07, measured inside a container with the Docker socket mounted and a Python client, one run per point. "Nautra now" is main with #21 (the engine and compiled guest kept for the life of the process) and #22 (transparent huge pages off).

| | Nautra 0.3.0 | Nautra now | Docker |
| --- | --- | --- | --- |
| Start, print one line, exit | 15.0 ms | 14.3 ms | 317 ms |
| Start the pqc-litmus probe (129 KB wasm) | 43.6 ms | 48.0 ms | |
| One request, one fresh isolated run | 7.0 ms | 4.4 ms | 339 ms (`--network none`: 310 ms) |
| Requests a second, 14 at a time | 531 | 2,103 | 2.0 (p50 7.1 s) |
| `[invoke]` server memory, idle / peak at 28 at a time | 99 / 366 MiB | 17 / 21 MiB | |
| 50 instances waiting at once, memory used on the VM | +1,857 MiB | +227 MiB | +246 MiB |

The start of a large guest got 4 ms slower with #22: compiling it touches more memory, now in 4 KiB pages. Fewer compiling threads would save more memory (+86 MiB for 50) but the probe would take 171 ms to start (`results-gce-arm-thp/`).
