# notes-api

An HTTP service in Rust that keeps its notes in one directory. It is the
whole of a small backend: a handler, and state on disk. The service opens no
port, because nautra listens for it, and everything it keeps is in the one
directory the run line gives it.

## Build

```bash
rustup target add wasm32-wasip2            # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone:

```bash
cd examples/rust/notes-api
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/notes_api.wasm
```

It is a library (`crate-type = ["cdylib"]`) that exports the `wasi:http`
handler through the [`wasi`](https://crates.io/crates/wasi) crate. There is
no `main`, no server loop and no socket in it.

## Run

```text
$ mkdir -p notes-data
$ nautra run -p 8080:80 -v ./notes-data:/data target/wasm/rust/notes-api.wasm
nautra: serving on http://127.0.0.1:8080
```

```text
$ curl -d 'high water at 04:12' http://127.0.0.1:8080/notes
noted; 1 in all
$ curl -d 'low water at 10:47' http://127.0.0.1:8080/notes
noted; 2 in all
$ curl http://127.0.0.1:8080/notes
high water at 04:12
low water at 10:47
```

The notes are a plain file on the host, `notes-data/notes.txt`, and are
there when the service is started again.

## What the run line decides

Mounted read-only, the service still answers and cannot be made to write:

```text
$ nautra run -p 8080:80 -v ./notes-data:/data:ro target/wasm/rust/notes-api.wasm
$ curl -d 'x' http://127.0.0.1:8080/notes
the note cannot be kept (Operation not permitted (os error 63)): run the service with -v DIR:/data, not read-only
```

`-p 8080:80` listens on this machine only; `-p 0.0.0.0:8080:80` is the wider
reach and has to be written out. Run without `-p`, nautra says what the
binary is:

```text
$ nautra run target/wasm/rust/notes-api.wasm
nautra: this is an HTTP service: publish it with -p, for example `nautra run -p 8080:80 target/wasm/rust/notes-api.wasm`
```

To keep it running in the background, give it a name: `nautra run -d --name
notes -p 8080:80 …`, then `nautra logs notes` and `nautra stop notes`. More in
[Running an HTTP service](../../../docs/guides/http-service.md).

## As an image

```bash
nautra build -t notes-api examples/rust/notes-api
nautra run -p 8080:80 -v ./notes-data:/data notes-api
```
