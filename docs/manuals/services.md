# Services

There are two ways to answer HTTP requests with a workload:

- a **service**: a component that exports an HTTP handler, published with
  `-p`;
- a **workload run once per request**: any command, published by `[invoke]`
  in a `nautra.toml`.

Either way the workload opens no port. Nautra listens, and decides where.

A third kind speaks whatever it likes: a **workload that listens itself**,
on an address the run gives it with `--allow-listen`. It is
[further down](#a-workload-that-listens-itself).

## A service

A component that exports a `wasi:http` handler (0.2 or 0.3) is a service.
It is given a port with `-p`:

```text
$ nautra run -p 8080 web.wasm
nautra: serving on http://127.0.0.1:8080

$ curl http://127.0.0.1:8080/tide/pool
GET /tide/pool from a wasm component
```

`-p` takes one port, not a mapping. A container binds a port inside and the
engine maps another to it; a Wasm service exports a function and has no
port of its own, so there is nothing to map to.

```text
$ nautra run -p 8080:80 web.wasm
nautra: '8080:80' maps one port to another, but a Wasm service has no port of its own: write -p 8080
```

| | Listens on |
|---|---|
| `-p 8080` | this machine only (`127.0.0.1`) |
| `-p 0.0.0.0:8080` | every IPv4 interface |
| `-p 192.168.1.20:8080` | one address |

Listening beyond this machine is the wider reach, so it is the one that has
to be written out.

A service gets the grants of any run: nothing by default. Requests are
handled side by side, and `--timeout` is a deadline for each request. The
service stops on Ctrl-C or SIGTERM.

Nautra tells the two kinds of workload apart and says so when the line does
not fit:

```text
$ nautra run web.wasm
nautra: this is an HTTP service: publish it with -p PORT, for example `nautra run -p 8080 web.wasm`
```

Nautra serves HTTP/1.1 without TLS. Put a proxy in front for TLS and
HTTP/2: see [Running an HTTP service](../guides/http-service.md).

## A workload run once per request

A program that reads stdin and writes stdout is published without being
changed: `[invoke]` in a [`nautra.toml`](../reference/nautra-toml.md) runs
it once for each POST, the request body on its stdin and what it writes as
the response.

```toml
[agent]
image = "agent.wasm"
secrets = ["MODEL_KEY@api.example.com"]

[invoke]
listen = "8080"            # PORT (this machine) or ADDRESS:PORT
token = "DOOR_TOKEN"       # the host variable holding the callers' bearer token
```

```text
$ nautra run -f nautra.toml
nautra: each POST runs the workload: http://127.0.0.1:8080/invocations

$ curl -H "Authorization: Bearer $DOOR_TOKEN" -d '{"prompt": "What does the note say?"}' localhost:8080/invocations
The note says: THE TIDE IS IN
```

Nothing is kept between requests. Any path is taken, and `GET /ping`
answers `{"status": "Healthy"}`. The workload is a WASI 0.1 module or a
WASI 0.2 or 0.3 command component. It is compiled once when the service
starts, and each request gets a fresh instance with the grants, tools and
deadline of any run.

Whoever reaches the address can run the workload, so beyond this machine
the file must say who may: a `token`, or `open = true` where a platform in
front of nautra authenticates. A file that listens beyond loopback and says
neither is refused. A file that listens on this machine and says neither is
for callers on this machine: a request from a web page of another site is
answered 403 ([nautra.toml](../reference/nautra-toml.md#invoke)).

### As CGI

With `cgi = true`, the request reaches the run the way CGI (RFC 3875) passes
it on, and any method is taken: `REQUEST_METHOD`, `PATH_INFO`,
`QUERY_STRING`, `CONTENT_TYPE`, `CONTENT_LENGTH`, and `HTTP_*` for the other
headers (`Authorization` is not passed on). The run starts its answer with a
header block: header lines, an empty line, then the body. `Status: 404 Not
Found` sets the status (200 when none is given, 302 with `Location`), and
the other headers are sent as written. An answer without a header block is
a 502 that says so.

```toml
[invoke]
listen = "8080"
cgi = true
```

## Which one

| | Service (`-p`) | Once per request (`[invoke]`) |
|---|---|---|
| the workload is | a `wasi:http` component | any command |
| state between requests | whatever the component keeps (0.3), none (0.2) | none |
| a request is | a call to the handler | a whole run |
| written for HTTP | yes | no: stdin to stdout |

## A workload that listens itself

A server that is not an HTTP handler holds its own socket: one that speaks a
database's protocol, Redis's, or lines of text, or that keeps a connection
open. The run gives it the address:

```text
$ nautra run --allow-listen 6379 kv-server.wasm
kv-server: listening on 127.0.0.1:6379; no /data: keys are kept in memory, until the run ends
```

`--allow-listen PORT` is `127.0.0.1:PORT`, this machine only, as `-p PORT`
is. Another address is written out, and `0.0.0.0:PORT` or `[::]:PORT` is
every one. The option repeats, one address each time.

**The workload binds the address it is given.** There is no second port to
map to, and nautra does not move a socket somewhere other than where the
workload asked. A server that binds every address by habit is refused under
a grant of this machine alone, and nautra says what would let it:

```text
$ nautra run --allow-listen 6379 kv-server.wasm 0.0.0.0:6379
nautra: the workload asked to listen on 0.0.0.0:6379, and this run lets it listen on 127.0.0.1:6379: have it bind 127.0.0.1, or grant --allow-listen 0.0.0.0:6379
```

**It opens nothing else.** A run with only `--allow-listen` can take a
connection and cannot make one: where it may go is still `--allow-net`.

**Who may connect** is whoever reaches the socket. Nautra does not know the
protocol and asks no caller who it is, so on an address beyond this machine
that is the workload's to do. With `--audit`, the bind, the listen and each
connection are on record, the connection with the address it came from.

| | `-p` | `--allow-listen` |
|---|---|---|
| who holds the socket | nautra | the workload |
| the workload is | a `wasi:http` component | a command that binds, listens and accepts |
| it speaks | HTTP | anything over TCP |
| requests side by side | handled by nautra | one thread: one loop over sockets that do not block |
| with `--record` | no | no |

What it does not do yet: UDP. A workload is a WASI 0.2 component here (Rust's
`wasm32-wasip2`); Go's `wasip1` has no sockets to listen with. The
[kv-server example](../../examples/rust/kv-server/README.md) is a server of
this kind, and [ADR-0007](../adr/0007-a-workload-that-listens.md) is why it
is this way.

## In the background, and kept running

All of these run in the background with `-d` like any run: see
[Background runs](background-runs.md). To keep one running across crashes
and reboots, see [Running an HTTP service](../guides/http-service.md#keeping-it-running).

## See also

- [ADR-0001 §7](../adr/0001-foundations.md): a service is published, not mapped
- [ADR-0003](../adr/0003-platforms.md): hosted agent platforms
