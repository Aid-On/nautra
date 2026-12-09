# nautra start

Start an ended background run again.

## Usage

```text
Usage: nautra start RUN…

Starts ended background runs again: the same line, under the same name and
id, the log carried on. Run it from the directory the run was started in.
What the line reads from the host (-e NAME, --secret, --env-file) is read
again, now.
```

## Examples

```text
$ nautra start web
web
```

A run that is still running is refused; `nautra restart` stops it first. A
run recorded by an older nautra, which did not keep the line it was started
with, cannot be started again.

## See also

[`nautra restart`](restart.md) · [Background runs](../../manuals/background-runs.md#starting-a-run-again)
