# Security model

What nautra confines, with what, and what it promises about it.

## The boundary

A workload is a WebAssembly instance. It has its own memory and can call
only what it imports. What it imports is [WASI](https://wasi.dev), and
nautra answers every one of those calls: opening a file, connecting a
socket, sending an HTTP request, reading a variable. A grant decides the
answer. There is no system call a workload makes on its own, and no path
around the imports.

The engine underneath is [wasmtime](https://wasmtime.dev). Its sandbox is
what holds a workload inside its instance, and nautra's job is to not give
that away: to hand the instance nothing the run line did not name.

Nothing here needs privilege. Nautra runs as an ordinary user, with no
capabilities, no daemon, no socket to one, no KVM and no setuid helper.

## What nautra promises

These are held as invariants in the code and checked by the integration
suite.

**A workload starts with nothing.** A new capability is a new grant on
`run`, never a default.

**Nothing an image says about itself opens anything.** `[wants]` is
displayed, and never applied.

**A name never leads inward.** No word reaches this machine, the networks
around it or cloud metadata: not a granted name, not `*`, not `public`.
Those addresses are reached only by a grant that writes them out, and a
refusal says which one. The address that was checked is the address that is
connected to, so a name that changes its answer reaches nothing new.

**A blob is checked against its digest wherever it is used**: pulled, read,
pushed, run. What runs is what the digest says, at the moment of running.

**A name without a registry is never sent anywhere.**

**A secret's real value exists only in nautra's own process.** The workload
holds a placeholder, and no record, log or run file holds the value. A
request to a destination granted with `--auth` is never sent
unauthenticated, and the credentials behind it are never in the workload.

**A registry login is offered to its own registry only**, and is stored
readable by its owner alone.

**Tools and agents are never published beyond this machine without the file
saying who may call**: a token, or `open = true`.

**An exchange a record shows as begun and not ended is never repeated.**

**Text that came from an image or a registry is stripped of control
characters before it is printed.**

## What is yours to decide

Nautra applies the line you wrote. It does not judge it.

- **A grant is trusted.** `--allow-net '*'` is the public internet, and a
  workload with it can send anything it holds to anyone. `-v "$HOME":/home`
  gives it your home.
- **A host a secret is bound to is trusted with the secret.**
- **`-e` puts a real value in the workload.** Use `--secret` for anything
  that would matter if it leaked.
- **A mount is the host directory itself.** What the workload writes there
  is written.
- **`-p 0.0.0.0:…` is reachable from the network.** Nautra adds no
  authentication to a service; `[invoke]` and `[mcp]` take a token.

## What nautra does not do

- **It does not judge the workload's behaviour.** A workload that was
  granted a destination may send it anything.
- **It does not verify who published an image.** A digest says an image is
  the bytes you named. It does not say whose they are. There is no signing
  and no policy on what may be pulled yet: pin by digest what must not
  change.
- **It does not encrypt its files.** Registry logins in `auth.json` are
  encoded, not encrypted, and protected by file permissions. Logs hold
  whatever a workload printed.
- **It does not bound disk or network volume.** `-m`, `--timeout` and
  `--fuel` bound memory, time and computation. A workload with a writable
  mount can fill it.
- **It does not confine native programs itself.** A native tool or check
  (`command = […]` in a `nautra.toml`) is confined by the host kernel
  through [Porta](https://github.com/almide/porta)'s sandbox, which is a
  dependency: Landlock, seccomp and namespaces on Linux, `sandbox-exec` on
  macOS. An entry the sandbox cannot hold to its words is refused, never run
  more openly.

## Seeing what a run did

`--audit FILE` appends one line of JSON for each decision at the run's
network boundary, the refusals included, and each tool call. It records
where a request went and what it carried by name, never a header value, a
query string or a secret. See the
[audit record reference](../reference/audit-record.md).

## Checking a host

A host that runs code for others can check that the walls hold before it
does:

```bash
python3 scripts/host-check.py nautra --wasm DIR_WITH_EXAMPLE_GUESTS
```

It runs the example guests the way such a host does and checks that a
connection is refused and is in the audit record, that the workload sees no
environment, that no write lands outside its mount, and that the deadline
ends a run. With `--unprivileged` it also checks that nothing runs as root
or with capabilities, that `/dev/kvm` is not opened, and that no run
connects to a Unix socket. CI runs it on Linux x86-64 and arm64 and holds
the two outcomes to be the same.

## Reporting a vulnerability

Privately, through GitHub: see [SECURITY.md](../../SECURITY.md).

## See also

- [ADR-0001](../adr/0001-foundations.md): the decisions everything is built on
- [Networking](networking.md), [Secrets](secrets.md)
