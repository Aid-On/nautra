# Record, replay, resume

`--record FILE` writes down every exchange at a run's boundary, in order:
each outbound HTTP request with its response, each tool call with its
result. The record can then be followed again.

```text
$ nautra run --record run.record -f nautra.toml "What does the note say?"
The note says: THE TIDE IS IN

$ nautra inspect run.record
record    run.record
wasm      sha256:…
run       -f nautra.toml What does the note say?
in        /home/you/project
exchanges 5 (3 http, 2 tool)
state     finished, exit code 0

$ nautra replay run.record
The note says: THE TIDE IS IN
nautra: the run matches its record: 5 exchange(s) replayed, nothing sent
```

## Replay

A replay runs the workload again and answers every exchange from the record.
No model is called, no tool is started, and no key is needed.

If the workload asks for anything other than what the record has next, the
run has left its record and ends with exit code 3. So a replay is also a
check: the same binary, given the same answers, still makes the same
requests.

What it is good for:

- **Reproducing** a run someone else had, without their keys.
- **Testing** a change to a prompt or a tool list against a known
  conversation, at no cost.
- **Reviewing** what an agent did: the record is the whole of what it saw.

## Resume

A run that stopped part-way is continued with `nautra run --resume FILE`.
The recorded exchanges are replayed, and the run goes on for real from
there, appending to the record.

Each exchange is written in two steps: the request before it is sent, and
the answer after. A run that stopped in between is known to have stopped
there. That exchange may or may not have taken effect, so it is never
repeated, and the run is not resumed past it. `inspect` says which state a
record is in:

| `state` | |
|---|---|
| `finished, exit code N` | the run ended by itself |
| `stopped after N exchange(s)` | it can be resumed |
| `stopped with an exchange in flight` | it cannot be resumed past that point |

## What a record is tied to

- **The exact binary.** The record holds the binary's digest, and is not
  followed with another.
- **The directory.** A record is followed from the directory it was made
  in, so that the paths on its line mean the same.
- **The line.** The record holds the `run` line it was made with, less the
  options that are about one invocation (`--record`, `-d`, `--name`).

## What a record holds, and does not

It holds what the workload received: response bodies and tool results. It is
as private as the run was.

It never holds a secret. Request headers are not recorded, and a secret is
only ever on a header.

The clock and random numbers are not recorded. A workload whose requests
depend on them will leave its record on replay.

Under `--record`, a streamed response reaches the workload all at once.

`--record` is for a run that ends. A published service (`-p`, `[invoke]`)
takes requests from outside, which a record cannot replay, so the two are
refused together.

## See also

- [`nautra replay`](../reference/cli/replay.md), [`nautra inspect`](../reference/cli/inspect.md)
- [Exit codes](../reference/exit-codes.md)
