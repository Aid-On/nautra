# ADR-0010: A Linux image runs under the same grants

Status: superseded by [ADR-0013](0013-nautra-is-the-kernel.md), 2026-12-13: every Linux image runs on nautra's own kernel, and the path below was removed. Issue: [#59](https://github.com/nautrahq/nautra/issues/59)

Most software is built for Linux, and nautra runs only what has a Wasm
build. A Linux kernel compiled to Wasm
([unkernel](https://github.com/pithings/unkernel)) makes it possible to run
the rest without a hypervisor, root or a daemon. What nautra has to add is
what it adds to a Wasm workload: a bound on what is reached, and keys that
are used without being held.

```text
nautra run --linux --secret API_KEY@api.example.com docker.io/library/python:3.13-alpine python3 script.py
```

## 1. Linux is booted in a process of its own

nautra boots it, but never in the process that holds a run's secrets: it
starts itself again as `nautra __linux`, which runs
[nautra-linux](https://github.com/nautrahq/nautra-linux). That is a project of
its own and an Almide package that nautra depends on, so it is built into
nautra's binary: one file to install, one release, and one wasmtime. It began
as [unkernel-rs](https://github.com/NJannasch/unkernel-rs) 0.11.3, by Nils
Jannasch and its contributors. What is
needed here is a small part of a general tool, held to what Nautra promises,
and it is becoming Almide a part at a time (ADR-0006). No policy is in it.
The process starts with an empty environment but for `PATH`, `HOME`, `TMPDIR`
and `XDG_CACHE_HOME`, so it never holds a secret's value.

## 2. The guest has no network device

A host of the kernel could give the guest a network with a list of allowed
hosts. `nautra __linux` has none: two policies that must agree are one too many,
and a request to another process of the host could not be told from any other.

The guest has `lo` and nothing else. One pipe, the standard input and output
of `nautra __linux pipe`, leads out of it. `nautra-guest` (`guest/linux`),
the first program in the guest, answers every name with an address of its
own in 127.64.0.0/16, accepts connections to them on 80, 443 and the ports
the grants name, and passes each on as a name, a port and bytes. The
workload is started in a chroot of the image, as the user and in the
directory the image names.

On the host, `native/engine/linux.rs` reads a connection as HTTP, and as
HTTPS behind a certificate made for that name and that run, whose authority
is in the image's trust store. Each request goes to `Outbound`, the one place
a Wasm workload's requests go. Grants, secrets, `--auth`, the ranges a name
may not lead into, the scrubbed answer and the audit record are that code and
no other.

The pipe is one, and the connections are many. Each way of each connection,
and the standard input, has a window of 256 KiB: its sender stops there until
the other end says it has taken some. Neither end ever waits on one connection
before reading the next message, so a server that stops reading holds up its
own upload and nothing else. A helper that sends past its window ends the run.

Nothing in the guest is trusted. A workload that takes `nautra-guest` over
can name a destination and send bytes to it, which is what it could do
already; it can also say what its own output and exit code were.

A connection whose TLS handshake or `Host` names another host than the one
that was looked up is refused.

## 3. The image is a disk, and a run's writes are dropped

A directory shared from the host does not hold an image: each file opened
there is a question to the host, and the owners and modes an image names
cannot be given to files of this machine without root. The image is unpacked once into a disk file, kept under its manifest's
digest in `cache/linux`, and each run writes to a copy in memory
(`--disk-snapshot`). `nautra builder prune` removes the disks.

The layers are checked against their digests and unpacked inside a guest, by
`nautra-guest` in a chroot of the new disk. An archive made to write outside
the place it is unpacked in has nowhere else to write, and nothing on this
machine reads it as an archive. A layer compressed with zstd is decompressed
first, on this machine, by [a decoder in Almide](https://github.com/almide/zstd)
that holds one window of at most 128 MiB; gzip is read in the guest. python:3.13-slim takes about 26 seconds, once.

### A run goes on from a guest that has booted

The first run of an image also boots a guest with its disk attached and
writes that guest, as it then is, to a file beside the disk, about 30 MB. Each
run goes on from it instead of booting. There is one for each size of memory,
and one that another build of nautra made is replaced.

The helper is in the guest's memory and waits there for the host, on a port
that is no network's. It takes one connection, the host's, and no other.

Nothing of a run is in the file, since it is made before there is one: no
directory, no name, no placeholder, no certificate. The workload starts after
the guest goes on, and the kernel takes new random numbers from the host at
that moment. The helper draws none that matter. A run changes neither the file
nor the disk.

With `--warm` the workload is started before there is a run as well, and the
file is made when the kernel says it waits in a read of its standard input.
It is asked for and never assumed, because the file then holds the program's
arguments and variables, and what it drew at random. So a run with a secret is
refused, since its placeholder would be in the file, and Python's generators
are seeded again: the helper gives it a handler for a signal that nothing else
uses, and sends that before any input. A disk given as a file of the user's
own may change, so a run of one boots.

`linux/arm64` is the only platform, since it is the guest's. A name stored as
a WebAssembly image is pulled again with `--linux`, as Docker does for another
`--platform`.

## 4. The helper is Go

It has to be a static Linux binary that accepts connections, starts a
program, and carries both over one pipe at once. Almide 0.71 cannot: values
shared between threads that outlive a `fan` are not in the language, and
`process` gives a child's output as text. Rust would need a Linux linker on
every machine that builds nautra; Go builds it anywhere with one command. It
decides nothing, so it is not where the policy has to be read.

Its release is a file named by its SHA-256 in `src/parts.almd`. The build is the same on every machine (one Go version, no
paths, no cgo), and CI builds it and holds the result to that digest, so the
file that is fetched is the source that is read.

It is fetched by the first run that needs it and hashed again at every
run. `nautra-guest` is not inside nautra's own binary: it would add 3 MB for
everyone, and make Go necessary to build nautra.

## 5. What it does not do

- Only HTTP/1.1 and HTTPS. No WebSocket, no other protocol, no address
  written as one.
- A program that pins a certificate, or carries its own trust store, fails.
- A placeholder inside a value encoded in any way but HTTP Basic's is not
  found, so the request goes out without the key.
- `-p`, `--record` and `--fuel` are refused. A Linux image may be a tool, a
  check, or an agent with tools; the record of a Wasm agent holds what its
  Linux tools answered.
- A mounted directory with more than 65,536 entries cannot be listed.
- `nautra inspect` has nothing to say of a Linux image. The grants are the
  only bound.
- The guest's processor is emulated. It is for what exists only for Linux.

## 6. Before this is more than a trial

- The kernel is GPL-2.0-only and is never in nautra's own files: `nautra __linux`
  fetches it from where it is published, pinned by its digest. Someone qualified checks that
  reading before a release.
