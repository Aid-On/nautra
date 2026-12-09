# kv-server

A key-value server that listens on a TCP port itself and speaks the Redis
protocol, so a Redis client library can talk to it as it is.

An HTTP service is a handler that nautra listens for (`-p`). This is the
other kind: a workload that holds its own socket and speaks a protocol of
its own choosing. The run gives it the port with `--allow-listen`, and it
is given nothing else: it can take a connection, and cannot make one.

## Build

```bash
rustup target add wasm32-wasip2            # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone:

```bash
cd examples/rust/kv-server
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/kv-server.wasm
```

It uses nothing but the standard library, whose sockets are WASI's.

## Run

In the background, with a directory to keep its changes in:

```text
$ mkdir my-data
$ nautra run -d --name kv --allow-listen 6379 -v ./my-data:/data target/wasm/rust/kv-server.wasm
7936da72727b

$ nautra logs kv
kv-server: listening on 127.0.0.1:6379; 0 keys from /data/kv.log, where changes are kept

$ nautra ps
ID            NAME  IMAGE                            STATUS   PORT            STARTED
7936da72727b  kv    target/wasm/rust/kv-server.wasm  running  127.0.0.1:6379  2026-12-09T23:39:28Z
```

A Redis client library reaches it. This is Python's `redis` (redis-py 8.2):

```python
>>> import redis
>>> kv = redis.Redis(port=6379, protocol=2, decode_responses=True)
>>> kv.set("port", "Hakodate")
True
>>> kv.incr("visits")
1
>>> kv.keys("port*")
['port']
```

and so does a person, since a command may be typed as a line:

```text
$ nc 127.0.0.1 6379
GET port
$8
Hakodate
INCR visits
:2
QUIT
+OK
```

It has `PING`, `ECHO`, `GET`, `SET`, `DEL`, `EXISTS`, `INCR`, `DECR`,
`INCRBY`, `DECRBY`, `KEYS` (`*` or `PREFIX*`), `DBSIZE` and `QUIT`, and
answers what a client says on connecting (`HELLO`, `CLIENT`, `SELECT 0`,
`COMMAND`). It speaks the older of the protocol's two versions: a client
that asks for the newer one is told so, and redis-py then falls back by
itself.

Every change is appended to `/data/kv.log` before it is answered, and read
back when the server starts:

```text
$ nautra stop kv
$ nautra start kv
$ nautra logs kv
kv-server: listening on 127.0.0.1:6379; 0 keys from /data/kv.log, where changes are kept
kv-server: listening on 127.0.0.1:6379; 3 keys from /data/kv.log, where changes are kept
```

## What the run line decides

Without the grant there is nowhere to listen:

```text
$ nautra run target/wasm/rust/kv-server.wasm
kv-server: cannot listen on 127.0.0.1:6379: Permission denied (os error 2); a run is given the port with --allow-listen, for example `nautra run --allow-listen 6379 kv-server.wasm`
```

`--allow-listen 6379` is this machine only. A server that asks for every
address is refused, and nautra says what would let it:

```text
$ nautra run --allow-listen 6379 target/wasm/rust/kv-server.wasm 0.0.0.0:6379
nautra: the workload asked to listen on 0.0.0.0:6379, and this run lets it listen on 127.0.0.1:6379: have it bind 127.0.0.1, or grant --allow-listen 0.0.0.0:6379
kv-server: cannot listen on 0.0.0.0:6379: Permission denied (os error 2); a run is given the port with --allow-listen, for example `nautra run --allow-listen 6379 kv-server.wasm`
```

Given the directory read-only, it answers and keeps nothing new:

```text
$ nautra run -d --name kv --allow-listen 6379 -v ./my-data:/data:ro target/wasm/rust/kv-server.wasm
$ nc 127.0.0.1 6379
GET port
$8
Hakodate
SET port Otaru
-ERR /data is read-only in this run: it was given with :ro
```

With `--audit FILE`, the socket it bound and each connection it took are on
record, the connection with the address it came from:

```text
{"address":"127.0.0.1","decision":"allow","kind":"socket","port":6379,"time":"2026-12-09T23:39:32Z","use":"TcpBind"}
{"address":"127.0.0.1","decision":"allow","kind":"socket","port":6379,"time":"2026-12-09T23:39:32Z","use":"TcpListen"}
{"address":"127.0.0.1","decision":"allow","kind":"socket","port":62948,"time":"2026-12-09T23:39:33Z","use":"TcpAccept"}
```

## One loop, no threads

A workload has one thread. The server is one loop over sockets that do not
block: it takes whoever has connected, reads what each client has sent,
answers, and sleeps a moment when there was nothing to do (a millisecond
while clients are busy, twenty once it has been quiet). Left alone it uses
about 0.2% of one CPU. See `main` in [`src/main.rs`](src/main.rs).

Whoever reaches the port may give any command: there is no password. On
`127.0.0.1` that is every program on this machine.

## As an image

```text
$ nautra build -t kv-server examples/rust/kv-server
$ nautra inspect kv-server
…
asks for  -v <dir>:/data, --allow-listen 6379

$ nautra run -d --name kv --allow-listen 6379 -v ./my-data:/data kv-server
```
