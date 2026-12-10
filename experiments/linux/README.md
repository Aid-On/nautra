# A Linux guest with no network device and no keys

A trial for [#59](https://github.com/Aid-On/nautra/issues/59), not a part of
nautra. It runs an unmodified Linux image on
[unkernel-rs](https://github.com/NJannasch/unkernel-rs) 0.11.3, used as it is
released, under grants and secrets shaped like nautra's.

```text
 guest: no network device, only lo            host
┌──────────────────────────────────┐        ┌──────────────────────────────┐
│ curl https://api.example.com     │        │ is the destination granted?  │
│   │ name → 127.64.0.1            │  one   │ put the secret in place of   │
│   ▼                              │  pipe  │   the placeholder, only for  │
│ nautra-guest on :80, :443, :53 ──┼────────┼─► the host it is bound to    │
└──────────────────────────────────┘        │ record, send, scrub          │
                                            └──────────────────────────────┘
```

The pipe is the standard input and output of `unkernel-rs wrap-mcp`. The
guest has no other way out, so a program needs no proxy setting, and one that
ignores such settings reaches nothing. The host ends TLS with an authority
made for the run and added to the image's trust store. Every decision is on
the host: taking over `nautra-guest` gains a workload nothing it could not
already ask for.

## Run it

Go, Python 3, OpenSSL and an `unkernel-rs` binary:

```bash
try/run.sh path/to/unkernel-rs           # attacks from inside python:3.13-alpine
LEAK=1 try/run.sh path/to/unkernel-rs    # the control: must fail
```

The keys are random and the servers are local.

## Measured on 2026-12-10, Apple M4 Pro, macOS 26.3

| | |
|---|---|
| start to end, `true` | 0.15 to 0.17 s |
| start to end, `python3 -c 'print(1)'` | 1.0 s |
| 32 MiB downloaded through the pipe and both TLS connections | 1.7 s |
| `pip install requests`, two hosts granted | 67 s with the import and two requests after it |

`pip` is slow because the guest's processor is emulated, not because of the
network.

## Found on the way

- **An image cannot be a shared directory.** unkernel-rs 0.11.3 refuses a
  file lookup with `EINVAL` once 512 names are held, and Linux holds every
  name it has seen. `python:3.13-alpine` is over it. Here the image is
  unpacked once into a disk file, and each run writes to a copy in memory.
- **`exec --stdin` reads its input to the end before the program starts.**
  `wrap-mcp` streams both ways.

## Not done

- Only HTTP and HTTPS, on ports 80 and 443. No WebSocket, no other protocol.
- A placeholder inside an encoded value (HTTP Basic) is not found, so the
  request goes out without the key.
- A program that pins a certificate or carries its own trust store fails.
- The workload's standard input, a terminal, published ports and mounts.
- The image's entrypoint, user, environment and working directory.
- The policy here is a copy in Go, to learn the shape. In nautra it is the
  grants, the secrets and the audit record that Wasm workloads already have.
- Linux hosts: tried on macOS only.
