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

An HTTP service is a library, not a program with a `main`: a crate of type
`cdylib` that exports the `wasi:http` handler, which the
[`wasi`](https://crates.io/crates/wasi) crate gives the types for. It is
built with the same command and run with `-p`. The
[notes-api example](../../examples/rust/notes-api/README.md) is one in a
hundred lines.

Crates that are Rust all the way down build as they are. One that wraps a C
or C++ library needs a compiler for WASI besides: see the next section.

## C and C++

[wasi-sdk](https://github.com/WebAssembly/wasi-sdk/releases) is clang with a
C library for WASI. Unpack a release, and:

```bash
$WASI_SDK_PATH/bin/clang --target=wasm32-wasip2 -O2 hello.c -o hello.wasm
nautra run hello.wasm
```

A Rust crate that compiles C in its build script finds the compiler by the
same variable, so a library reaches a workload this way too:

```bash
WASI_SDK_PATH=~/wasi-sdk/wasi-sdk-34.0-arm64-macos cargo build --release --target wasm32-wasip2
```

The [sqlite](../../examples/rust/sqlite/README.md) and
[duckdb](../../examples/rust/duckdb/README.md) examples are SQLite and
DuckDB built like that. What they met on the way holds for other C and C++:

- **C++ exceptions** work, compiled with
  `-fwasm-exceptions -mllvm -wasm-use-legacy-eh=false` and linked with
  `-lunwind`. Without the second flag clang 23 writes the older encoding,
  and nautra refuses the binary: *not a runnable component: failed to
  compile*.
- **There are no file locks.** `fcntl(F_SETLK)` is refused: *Not supported*
  from wasi-sdk 34's C library, *Invalid argument* from the one Rust 1.98
  links. A library that locks its files has to lock another way (SQLite
  built for WASI makes a directory beside the database), or be given the
  lock by the program around it (the DuckDB example).
- **Some of POSIX is emulated, some is not there.** `mmap`, `getpid` and
  signals are in libraries wasi-sdk has you ask for
  (`-D_WASI_EMULATED_MMAN` and `-lwasi-emulated-mman`, and so on). The limit
  on open files, the terminal's size, network interfaces and the path of a
  Unix socket are not there at all, and a large program needs a stand-in for
  each one it names. The DuckDB example's
  [`wasi/`](../../examples/rust/duckdb/wasi) directory is that list for
  DuckDB.

## Other languages

Anything that produces a WASI module or component runs: Zig, TinyGo, C# and
others, and interpreters compiled to Wasm for Python, JavaScript and Ruby.
What the integration suite runs on every change is narrower, and is what
the statements on this page were checked with: guests written in
[Almide](https://github.com/almide/almide), and the
[examples](examples.md) in Go and Rust, two of them over a C and a C++
library. If a binary from another toolchain does not run, that is a bug to
report.

## What a workload can expect

**Files.** Only what is under a directory given with `-v`, at the guest path
it was given. There is no working directory, no `/tmp` and no home unless
one is mounted. A path that leaves a mount with `..` or through a symlink is
refused.

On a read-only mount every change is refused, and that includes making a
directory that is already there: the answer is *not permitted*, where a
read-only disk would say *exists*. A program that makes its data directory
when it starts (Rust's `fs::create_dir_all`, `mkdir -p` in C) therefore
fails on a read-only mount; have it look whether the directory is there
first. Go's `os.MkdirAll` already does.

**Network.** Outbound sockets and HTTP to granted destinations. A service
exports an HTTP handler, and nautra listens for it. A program that listens
itself (`TcpListener::bind` in a Rust `wasm32-wasip2` build) does so on the
port the run publishes with `-p`, and on no other: it binds the address of
this machine as it is written there, `127.0.0.1` unless the run says
otherwise.
There is one thread, so a server is one loop over sockets that do not block
(`set_nonblocking`); the
[kv-server example](../../examples/rust/kv-server/README.md) is one.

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
| a Rust component with a SQL engine in it (the [sql example](../../examples/rust/sql/README.md)) | 4.0 MB | 300 ms |

For a command that is run often, build for size and leave out what is not
needed. In Rust, `opt-level = "s"`, `lto = true`, `codegen-units = 1`,
`panic = "abort"` and `strip = true` in the release profile took that last
binary from 11.7 MB and 550 ms, which is what cargo's own release profile
gives, to the 4.0 MB and 300 ms in the table. A service is compiled once,
when it starts, and not again for each request.

## Next

- Package the binary: [Images](../manuals/images.md)
- Grant it what it needs: [Grants](../manuals/grants.md)
