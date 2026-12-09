# kv

Keys and values in an embedded database. The database is
[redb](https://www.redb.org), which is Rust all the way down: it has
transactions and one file that survives a run killed half way, and it
builds for WASI with nothing but cargo.

A database that is a library has no server, so there is no port to grant
and no password to hand over. The whole database is one directory on the
run line, and a run that only reads is given it read-only.

## Build

```bash
rustup target add wasm32-wasip2            # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone:

```bash
cd examples/rust/kv
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/kv.wasm
```

## Run

```text
$ mkdir -p kv-data
$ nautra run -v ./kv-data:/data target/wasm/rust/kv.wasm set port Hakodate
$ nautra run -v ./kv-data:/data target/wasm/rust/kv.wasm set port:high 04:12
$ nautra run -v ./kv-data:/data target/wasm/rust/kv.wasm set tide in

$ nautra run -v ./kv-data:/data:ro target/wasm/rust/kv.wasm get port
Hakodate
$ nautra run -v ./kv-data:/data:ro target/wasm/rust/kv.wasm list port
port	Hakodate
port:high	04:12
```

`get` and `del` end with exit code 1 when the key is not there.

## What the run line decides

A run given the directory read-only can read the database and cannot change
it, whatever the program was asked to do:

```text
$ nautra run -v ./kv-data:/data:ro target/wasm/rust/kv.wasm set port Otaru
kv: /data/kv.redb cannot be opened to write (I/O error: Operation not permitted (os error 63)): run with -v DIR:/data, not read-only
```

With no directory there is no database at all:

```text
$ nautra run target/wasm/rust/kv.wasm get port
kv: /data/kv.redb cannot be read: run with -v DIR:/data
```

## As an image

```bash
nautra build -t kv examples/rust/kv
nautra run -v ./kv-data:/data kv set port Hakodate
```
