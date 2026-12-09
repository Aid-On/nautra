# ADR-0007: A workload that listens

Status: proposed, 2026-12-10

Until now a workload could not take a connection. A service was an HTTP
component: it exports a handler, and nautra listens for it (`-p`). The
documentation said a workload *cannot* listen, and listed it among what a
container does that a workload here does not.

That was nautra's choice and not the platform's. WASI 0.2 has listening
sockets (`wasi:sockets`: bind, listen, accept), wasmtime implements them,
and the standard library of a language built for `wasm32-wasip2` reaches
them (`TcpListener` in Rust). Nautra's check on every socket admitted
connections out and refused every bind but the one a connect makes for
itself. With the check opened for one address, a guest served connections
at once; nothing else had to change.

What cannot be an HTTP handler had no place here: a server that speaks a
protocol of its own (a database's, Redis's, a line protocol), or one that
keeps a connection open. This gives it one.

## 1. A grant, like every other

```
nautra run --allow-listen [ADDRESS:]PORT IMAGE
```

The workload may bind a TCP socket at that address and port, listen on it,
and accept whoever connects. The option repeats. In a composition file it is
`[agent] listen = ["6379"]`, and an image says it expects one with `[wants]
listen` in its Nautrafile, which is shown and compared like the rest of
`[wants]` and opens nothing.

- `PORT` alone is `127.0.0.1:PORT`: this machine only, as for `-p`. Another
  address is written out, `0.0.0.0:6379` or `[::]:6379` for every one.
- The address is an address. A name is refused when the line is read: the
  workload binds what it is given, and a name is not something to bind.
- A grant of every address of a family admits a bind to any one of them on
  that port. Otherwise the address and the port are held exactly.
- Nothing else is opened. A run with only `--allow-listen` reaches nothing:
  where a workload may go is still `--allow-net`, and a connection it
  accepted is one somebody made to it.

A workload starts with nothing (ADR-0001), and this is one more thing a run
line can name. Without it every bind is refused as before.

## 2. The workload binds the address it is given

There is no second port to map to and no rewriting of the address. The
engine is asked about each bind and says yes or no; it does not put a
socket somewhere other than where the guest asked.

A server that binds every address out of habit (`0.0.0.0`) is therefore
refused under a grant of this machine alone. The guest sees *permission
denied* with no words of the host's in it, so nautra says on stderr what it
asked for, what the run lets it have, and the grant that would let it:

```
nautra: the workload asked to listen on 0.0.0.0:6379, and this run lets it listen on 127.0.0.1:6379: have it bind 127.0.0.1, or grant --allow-listen 0.0.0.0:6379
```

## 3. Who may connect

Whoever reaches the socket. The address the socket is bound to is what
limits that: on `127.0.0.1`, programs on this machine.

Nautra does not know the protocol, so it cannot ask a caller who it is. For
the tools and agents nautra publishes itself, a file has to say who may call
before they are reachable from elsewhere (a token, or `open = true`). Here
the line that names an address beyond this machine is that statement, and
what the callers must present is the workload's to ask.

Each bind, each listen and each accepted connection is written to the audit
file, the last with the address it came from.

## 4. What it is not

- **Not `-p`.** With `-p` nautra listens, reads HTTP and hands each request
  to the component's handler. With `--allow-listen` the workload holds the
  socket and nautra sees bytes. A run is one or the other, and an HTTP
  component is still told to use `-p`.
- **Not recorded.** `--record` keeps the exchanges a run starts, so that it
  can be replayed. Connections that arrive from outside are not among them,
  and the two options are refused together.
- **TCP only.** A UDP socket is bound by one call and then answers whoever
  sent to it, so a grant for it has to say where its datagrams may go. That
  is not written yet, and a UDP bind is refused.
- **Not for a tool.** A tool is a call that ends. `[tools.*]` has no
  `listen`.
- **Not more than one thread.** A workload is one instance with one thread.
  A server here is one loop over sockets that do not block, which the
  standard library's sockets support. `examples/rust/kv-server` is one.

## 5. With a declaration

An Almide artifact that declares `Net.listen` (ADR-0005) is compared with
`-p` and `--allow-listen` alike: either answers it, and `--allow-listen` on
an image that declares no listening is said to be wider.

## Not decided yet

- A list of who may connect, held by nautra at each accept. The check is
  already asked about every accept with the caller's address.
- UDP, as above.
- A port the system picks (`--allow-listen 0`) and a way to learn it.
