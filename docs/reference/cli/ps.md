# nautra ps

List background runs.

## Usage

```text
Usage: nautra ps [-a] [-q] [--json]

Lists background runs.

  -a, --all           the ones that have ended too, with how they ended
  -q, --quiet         only the ids, one to a line
      --json          one JSON object to a line (also --format json)

STATUS is `running`, `exited (N)` for a run that ended by itself, or
`stopped` for one that was ended from outside.
```

## Examples

```text
$ nautra ps
ID            NAME  IMAGE     STATUS   PORT            STARTED
5398289e5ec8  web   web.wasm  running  127.0.0.1:8080  2026-12-09T09:41:38Z

$ nautra ps -a
ID            NAME          IMAGE       STATUS        PORT            STARTED
5398289e5ec8  web           web.wasm    running       127.0.0.1:8080  2026-12-09T09:41:38Z
78097f9e8970  clash         web.wasm    exited (125)  127.0.0.1:8080  2026-12-09T09:45:57Z
a4e65770fd36  hello-a4e657  hello.wasm  exited (0)    -               2026-12-09T09:45:59Z
```

For a script:

```bash
nautra ps -q | xargs nautra stop
nautra ps -a --json | jq -r 'select(.status == "exited" and .exit_code != 0) | .name'
```

Each JSON object has `id`, `name`, `image`, `status` (`running`, `exited` or
`stopped`), `exit_code` when it exited, `pid`, `publish`, `started`, `args`,
`line`, `cwd` and `log`.

`nautra container ls` is the same command.

## See also

[Background runs](../../manuals/background-runs.md) · [`nautra inspect`](inspect.md)
