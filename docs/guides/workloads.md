# Building a workload

Nautra runs WebAssembly that speaks [WASI](https://wasi.dev). Getting a
program into that shape is the compiler's job, and for most languages it is
one flag. This page says what to build, how to build it in Go and Rust, and
what a program can expect once it runs.

## What nautra runs

| Kind | Also called | Built by |
|---|---|---|
| core module, WASI preview 1 | `wasip1`, `wasm32-wasi` | most toolchains |
| component, WASI 0.2 | `wasip2` | Rust, and tools that wrap a module into a component |
| component, WASI 0.3 | `wasip3` | still experimental in wasmtime |

The binary's header says which it is, and `nautra inspect FILE.wasm` reads
it:

```text
$ nautra inspect app.wasm
file      app.wasm
kind      component
size      2.8 MB
reach     files, sockets, environment, clocks
```

`reach` is read from the binary's imports. It is the outer bound of what the
program can ever use: a binary that does not import sockets cannot reach the
network, whatever a run grants it.

A program that is a **command** has a `main` and ends. A program that is an
**HTTP service** is a component that exports a `wasi:http` handler, and is
run with `-p`: see [Services](../manuals/services.md).

## Go

The standard toolchain builds a WASI preview 1 module. Nothing is installed
besides Go 1.21 or newer:

```bash
GOOS=wasip1 GOARCH=wasm go build -o app.wasm .
nautra run app.wasm
```

Arguments, the environment, stdin, files under a mounted directory and the
exit code all work as they do natively. Go's standard library has no sockets
on this target: `net.Dial` fails even to a granted destination, and
`net/http` with it. A Go workload that needs the network uses a library that
speaks WASI's sockets or `wasi:http` itself.

A Go binary carries its runtime: a small program is two to three megabytes.

## Rust

Add the target once, then build for it:

```bash
rustup target add wasm32-wasip1 wasm32-wasip2
cargo build --release --target wasm32-wasip2
nautra run target/wasm32-wasip2/release/app.wasm
```

| | `wasm32-wasip1` | `wasm32-wasip2` |
|---|---|---|
| produces | a core module | a component |
| arguments, environment, stdin, files | yes | yes |
| `std::net` sockets | no: *operation not supported* | yes, to granted destinations |
| exit code | the one the program gave | 0 or 1: WASI 0.2 says only whether it failed |

With `wasm32-wasip2`, `std::net::TcpStream::connect` reaches a destination
the run grants and is refused otherwise:

```text
$ nautra run app.wasm 127.0.0.1:8080
connect: Permission denied (os error 2)

$ nautra run --allow-net 127.0.0.1:8080 app.wasm 127.0.0.1:8080
connected to 127.0.0.1:8080: HTTP/1.0 200 OK
```

## Other languages

Anything that produces a WASI module or component runs: C and C++ with
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk), Zig, TinyGo, C# and
others, and interpreters compiled to Wasm for Python, JavaScript and Ruby.
The examples in this repository are written in
[Almide](https://github.com/almide/almide). The integration suite runs the
Almide examples; Go and Rust are the other two the statements on this page
were checked with. If a binary from another toolchain does not run, that is
a bug to report.

## What a workload can expect

**Files.** Only what is under a directory given with `-v`, at the guest path
it was given. There is no working directory, no `/tmp` and no home unless
one is mounted. A path that leaves a mount with `..` or through a symlink is
refused.

**Network.** Outbound sockets and HTTP to granted destinations. A workload
cannot listen on a socket: a service exports an HTTP handler instead, and
nautra listens for it.

**Environment and arguments.** The variables the run gives and the image
sets, and nothing of the host's. The first argument is the file's or the
image's name.

**Stdin, stdout, stderr.** Stdout and stderr are nautra's own. Stdin is
closed unless the run has `-i`.

**Time and randomness.** The clock and a random source are always there.

**Processes and threads.** There are none: a workload cannot start a
program, fork or start a thread.

**Memory.** As much as it asks for, up to `-m` when the run sets it; a
32-bit Wasm memory ends at 4 GiB.

## Sizing a binary down

Nautra compiles a binary each time it starts a run, and a larger binary
takes longer to start. With nautra 0.4.0 on an Apple silicon laptop, from
the command to the workload's exit:

| Workload | Size | Time |
|---|---|---|
| the `hello` example | 4 kB | 7 ms |
| a Rust `wasm32-wasip1` module | 2.2 MB | 21 ms |
| a Rust `wasm32-wasip2` component | 2.8 MB | 25 ms |
| a Go `wasip1` module | 2.7 MB | 126 ms |

For a command that is run often, build with optimisation and leave out what
is not needed. A service is compiled once, when it starts, and not again
for each request.

## Next

- Package the binary: [Images](../manuals/images.md)
- Grant it what it needs: [Grants](../manuals/grants.md)
