# nautra ps

List background runs.

## Usage

```text
Usage: nautra ps [-a] [-q] [-n N] [-l] [--no-trunc] [-f FILTER]… [--format FORMAT]

Lists background runs, the newest first.

  -a, --all           the ones that have ended too
  -q, --quiet         only the ids, one to a line
  -n, --last N        the N started last, ended or not
  -l, --latest        the one started last
      --no-trunc      the command whole
  -f, --filter FILTER name=PART, id=START, status=running|exited,
                      ancestor=IMAGE, or exited=CODE
      --format FORMAT json, or a template over .ID .Image .Command
                      .CreatedAt .RunningFor .Ports .State .Status .Names,
                      with `table` in front for a header

STATUS is `Up` and for how long, `Exited (N)` for a run that ended by
itself, or `Exited` for one that was ended from outside.
```

## Examples

```text
$ nautra ps
CONTAINER ID  IMAGE     COMMAND     CREATED        STATUS         PORTS                   NAMES
5398289e5ec8  web.wasm  "web.wasm"  5 minutes ago  Up 5 minutes   127.0.0.1:8080->80/tcp  web

$ nautra ps -a
CONTAINER ID  IMAGE       COMMAND       CREATED        STATUS         PORTS                   NAMES
a4e65770fd36  hello.wasm  "hello.wasm"  1 minute ago   Exited (0)                             hello-a4e657
78097f9e8970  web.wasm    "web.wasm"    2 minutes ago  Exited (125)   127.0.0.1:8080->80/tcp  clash
5398289e5ec8  web.wasm    "web.wasm"    5 minutes ago  Up 5 minutes   127.0.0.1:8080->80/tcp  web
```

For a script:

```bash
nautra ps -q | xargs nautra stop
nautra ps -a --filter status=exited --format '{{.Names}} {{.Status}}'
nautra ps --format json | jq -r .Names
```

`nautra container ls` is the same command. Everything about one run is
`nautra inspect RUN`.

## See also

[Background runs](../../manuals/background-runs.md) · [`nautra inspect`](inspect.md)
