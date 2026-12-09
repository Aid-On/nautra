# reach

A program in Rust that says what it can reach. It lists its environment,
then tries each thing it is given: a path is listed or read, a `HOST:PORT`
is connected to. Run it to see what a run line opens, one grant at a time.

## Build

```bash
rustup target add wasm32-wasip2            # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone:

```bash
cd examples/rust/reach
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/reach.wasm
```

## Run

With nothing granted, nothing is there:

```text
$ nautra run target/wasm/rust/reach.wasm
environment          empty
/                    refused (No such file or directory (os error 44))
/etc/passwd          refused (No such file or directory (os error 44))
example.com:80       refused (Permission denied (os error 2))
```

Each grant turns one line around, and only that one:

```text
$ nautra run -e GREETING=hello -v ./examples/rust/sql/data:/data:ro --allow-net example.com:80 \
    target/wasm/rust/reach.wasm /data /data/tides.csv /etc/passwd example.com:80 example.org:80
environment          GREETING
/data                a directory, read-only: tides.csv
/data/tides.csv      a file of 172 bytes
/etc/passwd          refused (No such file or directory (os error 44))
example.com:80       connected to [2606:4700:10::ac42:93f3]:80: HTTP/1.1 200 OK
example.org:80       refused (Permission denied (os error 2))
```

The environment is the variables the run gives, not the host's. A directory
mounted without `:ro` reads `writable`.

## What was refused, on record

`--audit FILE` writes every decision about the network, refusals included:

```text
$ nautra run --allow-net example.com:80 --audit reach.jsonl \
    target/wasm/rust/reach.wasm example.com:80 example.org:80 169.254.169.254:80
…
$ cat reach.jsonl
{"decision":"allow","kind":"lookup","name":"example.com","time":"2026-12-09T12:44:43Z"}
{"address":"2606:4700:10::ac42:93f3","decision":"allow","kind":"socket","port":80,"time":"2026-12-09T12:44:43Z","use":"TcpConnect"}
{"decision":"deny","kind":"lookup","name":"example.org","time":"2026-12-09T12:44:43Z"}
{"address":"169.254.169.254","decision":"deny","kind":"socket","port":80,"time":"2026-12-09T12:44:43Z","use":"TcpConnect"}
```

## As an image

```bash
nautra build -t reach examples/rust/reach
nautra run reach
```
