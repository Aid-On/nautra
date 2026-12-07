# Nautra and Docker, each request in a fresh isolated run

How long it takes, and how much memory it holds, to run a program in a fresh sandbox per request: Nautra (wasm) against Docker (`docker run --rm` of a `FROM scratch` image). Both run the same Almide source. [日本語](README.ja.md)

## Results

On Google Cloud t2a-standard-8 (Ampere Altra, 8 Arm cores, 32 GB, Ubuntu 24.04, kernel 7.0, Docker 29.1.3), 2026-12-07. "Nautra now" is main with #21 (the engine and compiled guest kept for the life of the process) and #22 (transparent huge pages off).

| | Nautra 0.3.0 | Nautra now | Docker |
| --- | --- | --- | --- |
| Start, print one line, exit | 15.0 ms | 14.3 ms | 317 ms |
| Start the pqc-litmus probe (129 KB wasm) | 43.6 ms | 48.0 ms | |
| One request, one fresh isolated run | 7.0 ms | 4.4 ms | 339 ms (`--network none`: 310 ms) |
| Requests a second, 14 at a time | 531 | 2,103 | 2.0 (p50 7.1 s) |
| Requests a second, 28 at a time | 549 | 2,105 | |
| `[invoke]` server memory, idle / peak at 28 at a time | 99 / 366 MiB | 17 / 21 MiB | |
| 50 instances waiting at once, memory used on the VM | +1,857 MiB | +227 MiB | +246 MiB |
| xorshift64, 300 million rounds | 1.37 s | 1.37 s | 0.56 s (native 0.30 s plus start) |

Nautra is about 20 times faster to start and about 75 times faster per isolated request, and serves about 1,000 times as many isolated requests a second at 14 at a time. Memory is now level with Docker: in six rounds of 50 waiting instances Nautra took +128 to +280 MiB and Docker +240 to +264 MiB, so the honest claim is "the same or a little less".

Compute is where Nautra still loses: the wasm takes 4.5 times as long as the native build. The cause is in Almide's wasm output, not in Nautra or wasmtime: a logical shift was compiled as two nested function calls, and each call zeroes about 50 locals it never uses. With that one shift replaced by `i64.shr_u` in the wasm, the same program takes 0.41 s on this machine (native 0.30 s) and 0.54 s on Intel (native 0.53 s). The fix belongs in Almide and is in progress there.

`docker exec` into a container that is already running takes 46 ms, but every request then shares one container: it is the floor for Docker when isolation between requests is given up, not the same thing.

### Intel, Nautra 0.3.0

n2-standard-8 (Xeon 2.8 GHz, 8 vCPUs), same software. Not yet measured with #21 and #22.

| | Nautra 0.3.0 | Docker |
| --- | --- | --- |
| Start, print one line, exit | 11.7 ms | 299 ms |
| One request, one fresh isolated run | 8.5 ms | 323 ms (`--network none`: 300 ms) |
| Requests a second, 14 at a time | 379 | 1.9 |
| 50 instances waiting at once | +2,017 MiB | +297 MiB |
| xorshift64, 300 million rounds | 1.62 s | 0.82 s (native 0.54 s) |

## What is compared

- **The same source, built twice.** Each program in `src/` is built as wasm for Nautra and as a static Linux binary in a `FROM scratch` image for Docker (731 KB, as small as an image gets).
- **Timed from the same place.** The benchmark runs in a container on the same machine, with the Docker socket mounted, so `docker run` goes the way it normally does.
- **Programs.** `hello` prints a line (start-up). `mix` runs xorshift64 (compute; `fib(40)` was dropped because the native build folded it away). `echo` reads stdin and answers one line: one request per run, the way pqc-litmus's API uses Nautra.
- **Tools.** hyperfine for times; Python threads with `http.client` for concurrency (`urllib` gave false 1 to 6 s spikes).

## What it does not say

- **The isolation differs.** Docker shares the Linux kernel and separates with namespaces and cgroups; Nautra is a wasm sandbox that reaches nothing it was not granted. Docker runs anything; Nautra runs only wasm.
- **The memory numbers are noisy**, as the range above shows.
- **The start of a large guest got 4 ms slower with #22**: compiling it touches more memory, now in 4 KiB pages. Fewer compiling threads would save more memory (+86 MiB for 50) but the probe would take 171 ms to start (`results-gce-arm-thp/`).
- **Not measured on a hosted platform.**

## Running it

```
$ rustup target add aarch64-unknown-linux-musl
$ PROBE=<pqc-litmus>/api/src/main.almd ./build.sh   # PROBE is optional
$ ./run.sh results                                  # log and JSON in results/
```

On x86-64, set `TARGET=x86_64-unknown-linux-musl`. To measure a build of a branch, give its Linux binary as `NAUTRA_BINARY=path/to/nautra`.

## The recorded runs

| Folder | Machine | Nautra |
| --- | --- | --- |
| `results-gce-arm-pr21-pr22/` | GCE t2a-standard-8 | main with #21 and #22 |
| `results-gce-arm-0.3.0/` | GCE t2a-standard-8 | 0.3.0 |
| `results-gce-intel-0.3.0/` | GCE n2-standard-8 | 0.3.0 |
| `results-gce-arm-thp/` | GCE t2a-standard-8 | main against #22, and the settings tried for #22 |
| `results-mac-0.3.0/` | Docker Desktop, M4 Pro | 0.3.0, and #21 before and after (`beforeafter.txt`) |
