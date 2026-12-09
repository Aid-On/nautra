# nautra restart

Stop a background run and start it again.

## Usage

```text
Usage: nautra restart [-t DURATION] RUN…

Stops background runs, as `stop` does, and starts them again, as `start`
does. One that has already ended is only started.

  -t, --time DURATION   how long `stop` waits: 10s unless said
```

## Examples

```text
$ nautra restart web
web
```

Everything that could refuse the new start is checked before the run that
is there is stopped.

## See also

[`nautra start`](start.md) · [`nautra stop`](stop.md)
