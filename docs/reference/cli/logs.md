# nautra logs

Print what a background run has written.

## Usage

```text
Usage: nautra logs [-f] [-n LINES] RUN

Prints what a background run has written to stdout and stderr.

  -f, --follow        keep printing until the run ends
  -n, --tail LINES    only the last LINES lines (all: every line)

A log has no times in it yet, so -t, --since and --until are refused.
```

## Examples

```bash
nautra logs web            # all of it
nautra logs -n 20 web      # the last 20 lines
nautra logs -f web         # keep printing until the run ends
nautra logs -f -n 0 web    # only what is written from now on
```

Stdout and stderr are in one file, in the order they were written. `logs
-f` ends when the run does.

## See also

[Background runs](../../manuals/background-runs.md#logs)
