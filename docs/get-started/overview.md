# What Nautra is

Nautra is to WebAssembly what a container engine is to Linux containers: it
packages a `.wasm` binary as an image, moves it through any OCI registry, and
runs it.

```text
$ nautra build -t upper:v1 .
upper:v1  sha256:802fb65f45b0acc4f189fca1e7d3deb22aadf4f363c035a0bbdbdcc1969c04b5

$ nautra run upper:v1
nautra: this image asks for grants this run does not give: -v <dir>:/data
Error: fs.read_text("/data/in.txt"): Bad file descriptor (os error 9)

$ nautra run -v ./data:/data upper:v1
copied 5 characters from /data/in.txt to /data/out.txt
```

## The starting point is nothing

A container starts with a whole filesystem and a network, and is then
restricted. A Wasm workload starts with **nothing**: no directory, no
network, no environment variable, a closed stdin. Each option on the `run`
line opens one thing, and the `run` line is the whole policy of the run,
readable in one place.

| A run is given | with |
|---|---|
| a directory | `-v HOST:GUEST[:ro]` |
| an environment variable | `-e NAME=VALUE`, `-e NAME`, `--env-file FILE` |
| a network destination | `--allow-net HOST:PORT` |
| a key it uses without holding | `--secret NAME@HOST` |
| a port it is reached on | `-p PORT:PORT` |
| this terminal's stdin | `-i` |

Nothing an image says about itself opens anything. An image may state what
it needs (`[wants]` in its [Nautrafile](../reference/nautrafile.md)); nautra
shows that to the person running it and applies none of it.

## The unit is one Wasm binary

An image is one `.wasm` binary and a description of it, in the standard OCI
format. There are no layers to assemble, no base image and no operating
system inside. A core module (WASI preview 1) and a component (WASI 0.2 or
0.3) both run; the binary's header says which it is.

What this buys:

- **Small.** An image is the size of its binary: kilobytes to a few
  megabytes.
- **The same everywhere.** The binary is not built for a processor or an
  operating system. One image runs on Linux x86-64, Linux arm64 and macOS.
- **Checked where it is used.** Every blob is hashed against its digest when
  it is pulled, read, pushed and run, so what runs is what the digest says.

## No daemon, no root

`nautra run` is one process that runs one workload and exits with its exit
code. A background run (`run -d`) is that same process started once more
with no terminal; `ps`, `logs` and `stop` read a directory. Nothing runs as
root, nothing listens on a socket, and there is nothing to start before the
first command.

## What it is not

A Wasm workload is a program compiled to WebAssembly: see
[Building a workload](../guides/workloads.md) for what that takes in each
language. An ordinary `linux/arm64` image runs with `--linux`, on nautra's
own kernel, under the same grants and slower: see
[Linux images](../manuals/linux-images.md). Without `--linux` a Linux image
is refused, with a message that says so.

There is no shell inside a Wasm workload and no second process, so there is
no `exec`. A workload cannot start another process or a thread. What a Wasm
program can do is what [WASI](https://wasi.dev) gives it: files in the
directories it was granted, outbound sockets and HTTP to the destinations it
was granted, clocks, random numbers, its arguments and its environment. A
service is a component that exports an HTTP handler, and nautra is what
listens for it; a server that speaks another protocol listens itself, on an
address the run gives it.

## Where to go next

- [Install](install.md) nautra
- Follow the [quick start](quickstart.md)
- [Coming from Docker](../guides/coming-from-docker.md), command by command
