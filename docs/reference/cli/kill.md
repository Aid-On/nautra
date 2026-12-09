# nautra kill

Send background runs a signal.

## Usage

```text
Usage: nautra kill [-s SIGNAL] RUN…

Sends background runs a signal and does not wait. Exit code 1 if one was
not running.

  -s, --signal SIGNAL   KILL unless said: KILL, TERM, INT, HUP, QUIT, or a number
```

## Examples

```bash
nautra kill web             # SIGKILL
nautra kill -s TERM web     # ask, and do not wait
nautra kill -s 1 web        # by number
```

Only the names every system numbers alike are known by name. Any other
signal is written as its number.

## See also

[`nautra stop`](stop.md)
