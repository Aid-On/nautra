# Nautra as the first process of a small virtual machine

How fast a virtual machine whose kernel starts Nautra directly, as process 1, with no shell and no other program, answers its first `[invoke]` request, and how much memory it takes. Compared with the same machine started with a minimal ordinary first process (a 54 KB static C program that starts a native binary for each request), and with the same Nautra started as an ordinary process on the host. [日本語](README.ja.md)

## Results

Measured on 2026-12-08 on a Google Cloud n2-standard-8 (Xeon 2.8 GHz, 8 vCPUs, 32 GB, Ubuntu 24.04, host kernel 7.0.0-1021-gcp) with nested virtualization. Each guest is QEMU 8.2.2's `microvm` machine from Ubuntu's `qemu-system-x86` package, with KVM, 1 vCPU and 256 MiB. Nautra is this branch (main at e5eff77 and the change for process 1), built as the release builds it (static, musl, `--release --target-cpu portable`) with Almide 0.70.0-rc1 and rustc 1.100.1. Every value is the median of 12 boots, with the lowest and highest in brackets; the variants were booted in turn, not one after another.

Two guest kernels:

- **small**: Linux 6.8.12 from Ubuntu's `linux-source-6.8.0` package, `make tinyconfig` plus what this guest needs (`build-kernel.sh`, the configuration is `results-gce-intel/config-small`). Started as an uncompressed ELF file at its PVH entry point.
- **distro**: the kernel the host itself runs (`/boot/vmlinuz-7.0.0-1021-gcp`), unchanged, as the compressed bzImage it ships as.

| | Nautra, small kernel | plain init, small kernel | Nautra, distro kernel | plain init, distro kernel | Nautra on the host, no VM |
| --- | --- | --- | --- | --- | --- |
| **QEMU launched to first 200 answer (ms)** | **136.2** (129.7..140.6) | 84.0 (80.1..88.6) | 615.5 (608.2..635.2) | 554.4 (543.8..564.7) | 9.3 (8.8..10.6) |
| QEMU launched to process 1's first line (ms) | 114.5 (108.2..118.7) | 80.2 (76.5..83.5) | 592.0 (584.8..609.1) | 550.2 (540.0..560.5) | |
| QEMU launched to "listening" line (ms) | 120.9 (114.0..124.8) | 81.7 (77.8..85.4) | 598.6 (591.1..616.9) | 551.8 (541.4..562.2) | 2.6 (2.5..3.4) |
| Kernel clock when process 1 starts (ms) | 41.1 (39.5..43.2) | 20.6 (19.5..21.5) | 238.7 (235.9..246.9) | 211.7 (207.0..213.2) | |
| **Guest: RSS of the server, idle after one request (MiB)** | **17.0** (16.5..17.3) | 0.1 | 17.0 (16.5..17.4) | 0.1 | 21.1 (20.8..21.2) |
| Guest: RSS of process 1, when it is not the server (MiB) | 4.6 (4.4..4.7) | | 4.6 (4.4..4.7) | | |
| Guest: memory in use, MemTotal minus MemAvailable (MiB) | 58.6 (58.6..60.4) | 13.2 (13.2..13.2) | 76.1 (76.0..76.7) | 41.5 (41.4..41.7) | |
| **Host: RSS of the QEMU process (MiB)** | **154.1** (153.9..154.2) | 71.5 (71.4..71.6) | 271.4 (265.6..271.6) | 200.9 (195.0..201.1) | |

Sizes:

| File | Bytes | gzip -9 |
| --- | --- | --- |
| small kernel, `vmlinux-small` (uncompressed ELF, stripped) | 14,096,312 | 1,913,908 |
| small kernel as a bzImage | 1,565,696 | |
| distro kernel, `vmlinuz-7.0.0-1021-gcp` | 17,238,408 | |
| initramfs with Nautra: `nautra`, `invoke.toml`, `echo.wasm`, `/dev/console` | 30,867,968 | 11,515,559 |
| `nautra` (static, stripped) | 30,862,416 | 11,513,051 |
| initramfs with the plain init: `init`, `echo`, `/dev/console` | 906,752 | 412,246 |
| plain init (static, stripped) | 54,688 | |
| `echo` (native, static, stripped) | 850,952 | |
| `echo.wasm` | 3,787 | |

`results-gce-intel/` holds every boot (`runs.jsonl`), what each guest printed with the host time of each line (`console-*.txt`), the exact QEMU command lines (`qemu.txt`) and the versions and sizes (`machine.txt`).

### Earlier measurements on the same machine type, for comparison

From `bench/docker-comparison/` (pull request #26), on another n2-standard-8 on the same day, the same `echo` program:

| | ms |
| --- | --- |
| `docker run --rm --network none`, start, print one line, exit | 248 (241..270) |
| `docker run --rm -i --network none`, one request, one at a time (p50) | 249 (236..264) |
| `crun run`, start, print one line, exit | 7.7 (7.3..8.0) |
| `crun run`, one request, one at a time (p50) | 7.8 (7.4..8.8) |
| Nautra `[invoke]` already running, one request, one at a time (p50) | 0.5 (0.5..0.5) |

## What the numbers say

- **With the small kernel, a virtual machine whose process 1 is Nautra answers its first `[invoke]` request 136 ms after QEMU is launched**, and QEMU's process then holds 154 MiB on the host. In the guest, Nautra holds 17.0 MiB serving and 4.6 MiB as process 1, and the whole guest uses 58.6 MiB.
- **Nautra as process 1 costs 52 ms and 83 MiB of host memory more than the minimal ordinary first process.** Of the 52 ms, 34 ms come before process 1 starts: the initramfs is 30 MB larger, because the Nautra binary is, and QEMU has to load it and the kernel has to unpack it. After that, Nautra takes 6 ms to listen and 15 ms to answer the first request, where the plain init takes 1.5 ms and 2 ms. On the host, without a virtual machine, the same Nautra answers its first request 9.3 ms after it is started. The 30 MB binary also stays in the guest's memory, as the initramfs is a file system in memory.
- **The kernel decides most of the time.** With the distribution's kernel, unchanged, the same Nautra answers after 616 ms, 4.5 times as long. Two settings matter for it: with the `microvm` machine's default clock (`rtc=auto`), that kernel waited about 1.8 s twice for a clock that did not answer, so `rtc=on` is given; and when its own messages are printed on the serial port, writing them takes about a quarter of a second, so `quiet` is given to every guest. Starting the small kernel as a compressed bzImage instead of at its PVH entry took about 280 ms to reach the point where a missing init stops the kernel, against about 100 ms (3 tries each, not in the table).
- **Against Docker on the same machine type**, a whole virtual machine booted with Nautra answers its first request (136 ms) sooner than `docker run --rm` starts one container and answers one request (249 ms). Against a container runtime called directly it does not: `crun` starts a container and answers in 7.8 ms. A virtual machine is a stronger boundary than either, and that is what this costs.

### What can be said, and what cannot

Can be said, with the conditions:

- "On a Google Cloud n2-standard-8, a QEMU microvm (KVM, 1 vCPU, 256 MiB) with a tinyconfig kernel (1.5 MB as a bzImage; started as its 14 MB ELF file) and Nautra as process 1 answers its first `[invoke]` request 136 ms (130 to 141 ms) after QEMU is launched. QEMU then holds 154 MiB; Nautra holds 17 MiB in the guest."
- "Nautra needs no shell, no init system and no other program in the guest: the initramfs holds the Nautra binary, the composition file and the wasm file."
- "That is 52 ms more than the same machine with a 54 KB C program as process 1 that starts a native binary for each request."

Cannot be said:

- Anything about Firecracker, Cloud Hypervisor or another virtual machine monitor: none was run. They start faster than QEMU, but how much faster here was not measured.
- That the numbers hold on bare metal. The guest ran under nested virtualization (KVM inside a Google Cloud VM), where every exit from the guest goes through two hypervisors.
- That a virtual machine with Nautra starts faster than a container in general: `crun` is 17 times as fast to a first answer. Only `docker run` is slower.
- How many requests a second the guest serves, or the latency of later requests: only the first request was measured.
- The memory cost of the next virtual machine: QEMU's RSS includes QEMU itself and the guest memory the guest has touched; 256 MiB was not tuned, and shared pages between QEMU processes were not measured.
- The kernel's own clock when process 1 starts (41 ms for the small kernel) is not the kernel's start time: that clock begins partway into the kernel's start. The time from launch is what to quote.

## What Nautra needed to be process 1

`native/engine/init.rs`, called first thing in `main`. It does nothing unless nautra's process id is 1 or `NAUTRA_INIT=1` is set.

- **Split in two.** The kernel ignores a signal whose default action ends a process when it is sent to process 1, makes process 1 the parent of every process whose parent ends, and panics when process 1 exits. So nautra forks before anything else: the parent stays process 1, waits for every child (no zombies), passes SIGTERM, SIGINT, SIGHUP, SIGQUIT, SIGUSR1 and SIGUSR2 on to nautra, and when nautra ends it powers the machine off. The child runs the command line like any nautra. In a container, where nautra is process 1 of a pid namespace, the parent exits with nautra's exit code instead of powering off.
- **Mount what is missing.** When the kernel started it with nothing mounted, it mounts `/proc`, `/sys` and `/dev` (devtmpfs) and makes `/tmp`. A file system already mounted, as in a container, is left alone.
- **Bring up the network.** It brings up `lo`, and, when the kernel command line has `ip=ADDRESS::GATEWAY:NETMASK::DEVICE`, gives that device the address and the default route. The kernel can do this itself (`CONFIG_IP_PNP`), but the distribution's kernel is built without it; the small kernel here is built without it too, so that both use the same code. There is no DHCP and no name server.
- **Print without panicking.** A message that cannot be written (no console) is dropped; `eprintln!` would panic, and a panic in process 1 stops the kernel.
- `NAUTRA_INIT_REPORT=N` prints the memory line every N seconds. It is for this measurement and is off unless set.

With the distribution's kernel the machine powers off when nautra ends (a `run` of `echo.wasm` booted, ran and powered off in 648 ms). The small kernel is built without ACPI, so it cannot power off: it halts, and QEMU has to be ended from outside.

Checked in `scripts/integration.py` (`first_process_checks`): output and exit codes come through, nautra runs in a second process, SIGTERM is passed on and the server ends with nothing left running, and, where `unshare` is allowed, the same as process 1 of a pid namespace (Ubuntu 24.04 does not allow it unprivileged; it was checked by hand with `sudo unshare --pid --fork`).

## How it is measured

- **The guest.** `rdinit=/nautra -- run -f /invoke.toml` on the kernel command line: `invoke.toml` publishes `echo.wasm` with `[invoke]` on `0.0.0.0:8080`, with a 32 MiB memory limit and a 25 s timeout, the same as `bench/docker-comparison/invoke.toml`. `echo` reads its stdin and prints how many characters it got.
- **The baseline.** `src/plain-init.c` as `rdinit=/init`: it mounts `/proc`, configures the network the same way, listens on port 8080 and, for each POST, starts `/echo` (the same Almide program built as a static Linux binary) with the body on stdin. It is the smallest ordinary first process that does the same job, a fresh process per request, without isolating it.
- **The network.** QEMU's user network with a forwarded port (`hostfwd=tcp:127.0.0.1:18080-:8080`) and a virtio-net device on virtio-mmio.
- **The clock.** `run.py` starts QEMU and reads the serial console, noting the host time of each line. When the guest prints that it listens, it sends a POST (again every 2 ms if it fails) and notes when a 200 arrives. It does not send requests before that: QEMU's user network accepts a connection on the host at once, and a connection made before the guest's network is up waits a second or more for TCP to try again, which would be measured as boot time. The time between the "listening" line and the answer includes the first request.
- **Memory.** After the first answer the guest is left idle for 4 s; process 1 prints, every second, the server's VmRSS, its own, and MemTotal minus MemAvailable; the last line is taken. Then the RSS of the QEMU process is read on the host.
- **Nautra on the host** is the same binary, run as `nautra run -f` with the same composition listening on 127.0.0.1, timed the same way.
- **The kernel command line**, for both kernels: `console=ttyS0 quiet reboot=t panic=-1 ip=10.0.2.15::10.0.2.2:255.255.255.0::eth0:off NAUTRA_INIT_REPORT=1`, then for the small kernel `virtio_mmio.device=512@0xfeb00e00:12`, then `rdinit=...`. The QEMU flags are in `results-gce-intel/qemu.txt`; the machine is `microvm,rtc=on` for the distro kernel and `microvm,rtc=on,acpi=off,auto-kernel-cmdline=off` for the small one (without ACPI QEMU would add the virtio device to the command line itself, but after `--`, where it would become an argument of process 1).

## Running it

On an x86-64 Ubuntu 24.04 machine with `/dev/kvm` (on Google Cloud, a VM created with `--enable-nested-virtualization`):

```
$ bash bench/microvm/setup.sh                      # apt packages; then log in again for the kvm group
$ curl -fsSL https://sh.rustup.rs | sh             # Rust, as the release workflow installs it
$ rustup target add x86_64-unknown-linux-musl
$ bash scripts/install-almide.sh
$ bash bench/microvm/build.sh                      # nautra, echo, plain init, initramfs, distro kernel
$ bash bench/microvm/build-kernel.sh               # the small kernel
$ bash bench/microvm/bench.sh results 12
```

Everything comes from Ubuntu's packages except Rust and Almide. `summarize.py RESULTS` prints the table again.
