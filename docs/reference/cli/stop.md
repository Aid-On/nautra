# nautra stop

Ask background runs to end, then end them.

## Usage

```text
Usage: nautra stop [-t DURATION] RUN…

Asks background runs to end (SIGTERM), waits, then ends them (SIGKILL).
Exit code 1 if one was not running.

  -t, --time DURATION   how long to wait: 10s unless said; a plain number is seconds
```

## Examples

```text
$ nautra stop web
web

$ nautra stop -t 2s web api
web
api
```

A service closes down on SIGTERM and shows afterwards as `exited (0)`. A run
that had to be killed shows as `stopped`.

## See also

[`nautra kill`](kill.md) · [`nautra restart`](restart.md)
