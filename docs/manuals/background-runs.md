# Background runs

`-d` starts a run in the background and prints its id. There is no daemon
behind it: the run is one more nautra process with no terminal, and what
nautra knows about it is a directory under `~/.nautra/runs`.

```text
$ nautra run -d --name web -p 8080:80 web.wasm
5398289e5ec8

$ nautra ps
ID            NAME  IMAGE     STATUS   PORT            STARTED
5398289e5ec8  web   web.wasm  running  127.0.0.1:8080  2026-12-09T09:41:38Z

$ nautra logs web
nautra: serving on http://127.0.0.1:8080

$ nautra stop web
web
```

## Naming a run

A run is named with `--name`. Without one it is named after its image and
the start of its id, such as `web-539828`. A name is used once: a second run
under a name that exists is refused until the first is removed.

Every command that takes a `RUN` takes its name, its id, or the start of its
id when that is enough to tell it apart.

## The commands

| | |
|---|---|
| `nautra run -d [--name NAME] [--rm] …` | start in the background; `--rm` forgets the run when it ends |
| `nautra ps [-a] [-q] [--json]` | running runs; `-a` adds the ones that ended, with how |
| `nautra logs [-f] [-n LINES] RUN` | what it wrote to stdout and stderr |
| `nautra inspect RUN` | which process it is, the line it was started with, where its log is |
| `nautra stop [-t 10s] RUN…` | SIGTERM, then SIGKILL after the wait |
| `nautra kill [-s SIGNAL] RUN…` | a signal, at once |
| `nautra wait RUN…` | wait for runs to end, and print their exit codes |
| `nautra start RUN…` | start an ended run again |
| `nautra restart [-t 10s] RUN…` | stop a run and start it again |
| `nautra rm [-f] RUN…` | forget an ended run and its log; `-f` stops it first |
| `nautra container prune [-f]` | forget every ended run |

## A run that fails at once

A run that cannot start is reported by `run -d` itself, with its exit code,
instead of being left to be found in `ps`:

```text
$ nautra run -d --name clash -p 8080:80 web.wasm
nautra: cannot listen on 127.0.0.1:8080: Address already in use (os error 48)
nautra: clash ended at once with exit code 125
```

Such a run stays in `ps -a` as `exited (125)`, with its log, until it is
removed. What can be refused before anything is started (an image that is
not there, a mount that is not a directory, an option that is not one) is
refused in front of you, and no run is recorded at all.

## Status

| `STATUS` | Means |
|---|---|
| `running` | the process is there |
| `exited (N)` | it ended by itself, with exit code `N` |
| `stopped` | it was ended from outside before it could say how |

A service that is stopped with SIGTERM closes down and exits 0, so it shows
as `exited (0)`. A run that is killed shows as `stopped`.

```text
$ nautra ps -a
ID            NAME  IMAGE     STATUS      PORT            STARTED
5398289e5ec8  web   web.wasm  exited (0)  127.0.0.1:8080  2026-12-09T09:41:38Z
```

## Logs

A run's stdout and stderr go to one file, in the order they were written.

```bash
nautra logs web            # all of it
nautra logs -n 20 web      # the last 20 lines
nautra logs -f web         # keep printing until the run ends
nautra logs -f -n 0 web    # only what is written from now on
```

The log is kept until the run is removed. Nautra does not rotate it.

## For a script

```bash
nautra ps -q                                   # ids, one to a line
nautra ps -a --json                            # one JSON object to a line
nautra inspect --format json web               # one JSON object
nautra ps -a --json | jq -r 'select(.status == "exited" and .exit_code != 0) | .name'
```

`nautra wait RUN` blocks until the run has ended and prints its exit code,
or `stopped`:

```text
$ nautra run -d --name job job.wasm
0c5d1a3e9b7f
$ nautra wait job
0
```

## Starting a run again

`start` starts an ended run again; `restart` also stops one that is still
running. It is the same run: the same name and id, the same line, the log
carried on.

```text
$ nautra restart web
web
```

A run is started again as it was started the first time, which has two
consequences:

- **Run it from the same directory.** A path on the line (`-v ./data:/data`,
  `-f nautra.toml`, a `.wasm` file) means what it meant when the line was
  written. From another directory the command is refused and says where to
  go.
- **What the line reads from the host is read again.** `-e NAME`,
  `--secret NAME@HOST` and `--env-file FILE` take their values from the
  shell that starts the run, now. A secret is never stored between starts.

## What does not happen

Nothing restarts a run that ends, and a background run does not survive a
reboot: there is no daemon to start it. A service that has to keep running
is given to the host's supervisor, which is what
[Running an HTTP service](../guides/http-service.md#keeping-it-running)
describes.

## Removing

```bash
nautra rm web              # an ended run
nautra rm -f web           # stop it first
nautra system prune        # say what would go, and ask: every ended run, every unused blob
nautra system prune -f     # remove them without asking
```

Removing a run removes its log.

## See also

- [ADR-0001 §6](../adr/0001-foundations.md): no daemon
- [`nautra ps`](../reference/cli/ps.md), [`nautra logs`](../reference/cli/logs.md)
