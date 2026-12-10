# ADR-0007: A workload that listens

Status: proposed, 2026-12-10

Until now a workload could not take a connection. A service was an HTTP
component: it exports a handler, and nautra listens for it. The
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
nautra run -p [ADDRESS:]PORT:PORT IMAGE
```

The workload may bind a TCP socket at that address and port, listen on it,
and accept whoever connects. The option repeats. In a composition file it is
`[agent] publish`, and an image says which ports it has with `[wants] ports`
in its Nautrafile, which is shown and compared like the rest of `[wants]`
and opens nothing.

The option is `-p`, the one word there is for a port, and the same one that
publishes an HTTP service ([ADR-0008](0008-dockers-words.md)). This record
first gave it a word of its own, `--allow-listen`, on the ground that the
two differ in who holds the socket. What a run line grants is the same in
both, a port of this machine that leads to the workload, and who holds the
socket follows from what the workload is. Two words for one grant would
have been two ways to write a line.

- `-p 6379:6379` is `127.0.0.1:6379`: this machine only. Another address is
  written out, `0.0.0.0:6379:6379` or `[::]:6379:6379` for every one.
- The address is an address. A name is refused before the workload starts:
  the workload binds what it is given, and a name is not something to bind.
- A port published on every address of a family admits a bind to any one of
  them on that port. Otherwise the address and the port are held exactly.
- Nothing else is opened. A run with only a published port reaches nothing:
  where a workload may go is still `--allow-net`, and a connection it
  accepted is one somebody made to it.

A workload starts with nothing (ADR-0001), and this is one more thing a run
line can name. Without it every bind is refused as before.

## 2. The workload binds the port of this machine

There is no rewriting of the address. The engine is asked about each bind
and says yes or no; it does not put a socket somewhere other than where the
guest asked. So the two sides of the `-p` are the same port, and a line
that names two different ones is refused before anything runs:

```
nautra: -p 127.0.0.1:16379:6379 would map port 16379 of this machine to port 6379 of the workload. A workload that listens binds the port of this machine itself, and nothing maps one port to another yet: write -p 6379:6379, or have it listen on 16379
```

A server that binds every address out of habit (`0.0.0.0`) is likewise
refused where its port is published on this machine alone. The guest sees
*permission denied* with no words of the host's in it, so nautra says on
stderr what it asked for, what the run lets it have, and the option that
would let it:

```
nautra: the workload asked to listen on 0.0.0.0:6379, and this run publishes the port on 127.0.0.1:6379: have it bind 127.0.0.1, or publish it with -p 0.0.0.0:6379:6379
```

In a container the workload's side of a published port is a world of its
own: it binds any address and any port there, and the engine joins that to
a port of the machine. Giving a workload here the same, so that it binds
what it likes and nautra places the socket where the line says, is the next
step, and is what both refusals above are waiting for.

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

- **Not an HTTP service, though it is written the same way.** For a
  component that exports a handler nautra listens, reads HTTP and hands it
  each request. Here the workload holds the socket and nautra sees bytes.
  Which one a run is follows from the workload, never from the line.
- **Not recorded.** `--record` keeps the exchanges a run starts, so that it
  can be replayed. Connections that arrive from outside are not among them,
  and `--record` is refused with a published port.
- **TCP only.** A UDP socket is bound by one call and then answers whoever
  sent to it, so a grant for it has to say where its datagrams may go. That
  is not written yet, and a UDP bind is refused.
- **Not for a tool.** A tool is a call that ends. `[tools.*]` has no
  `publish`.
- **Not more than one thread.** A workload is one instance with one thread.
  A server here is one loop over sockets that do not block, which the
  standard library's sockets support. `examples/rust/kv-server` is one.

## 5. With a declaration

An Almide artifact that declares `Net.listen` (ADR-0005) is answered by a
`-p`, and a `-p` on an image that declares no listening is said to be
wider.

## Not decided yet

- The workload's side of a port as its own, as in section 2: any address
  and any port there, placed by nautra where the line says. With it comes a
  port of this machine mapped to another port of the workload.
- A list of who may connect, held by nautra at each accept. The check is
  already asked about every accept with the caller's address.
- UDP, as above.
- A port the system picks, which is what Docker does for `-p PORT` alone,
  and a way to learn it.
