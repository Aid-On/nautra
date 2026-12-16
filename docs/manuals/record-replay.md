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

## A Linux image

A run of a Linux image (`--linux`) is recorded whole: every answer of the
clock, every random number, what came from the network, standard input,
signals and shared directories, and where its threads took turns.

```text
$ nautra run --linux --record run.record docker.io/library/python:3.13-alpine \
    python3 -c 'import time; print(time.time(), {"a", "b", "c"})'
1797400000.5194323 {'b', 'c', 'a'}

$ nautra replay run.record
1797400000.5194323 {'b', 'c', 'a'}
nautra: the run matches its record: nothing sent, nothing written
```

The replay makes the same system calls in the same order, and checks its
output, its exit code, and what it would have sent or written against the
record. It connects nowhere, and leaves a shared directory as it is.

- The record is refused before the program starts if it was changed or cut
  short, if the run was stopped, or if nautra's kernel, the image or the line is
  another. A record made on arm64 is replayed on x86-64, and the other way
  round. A refusal shows damage, not who made the record: whoever changes one
  can also make it whole again.
- It holds the files of each shared directory, as they were when the run
  started, and everything the program read from the network. A secret's value is
  not in it.
- Recording takes about 1% more time. A replay takes two to three times as long
  as the run.
- It cannot be resumed, and `--warm`, `-p` and tools cannot be recorded.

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

For a Wasm workload, the clock and random numbers are not recorded. One whose requests
depend on them will leave its record on replay.

Under `--record`, a streamed response reaches the workload all at once.

`--record` is for a run that ends. A published service (`-p`, `[invoke]`)
takes requests from outside, which a record cannot replay, so the two are
refused together.

## See also

- [`nautra replay`](../reference/cli/replay.md), [`nautra inspect`](../reference/cli/inspect.md)
- [Exit codes](../reference/exit-codes.md)
