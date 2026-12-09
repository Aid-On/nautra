# nautra rm

Forget background runs and their logs.

## Usage

```text
Usage: nautra rm [-f] RUN…

Forgets background runs that have ended, and their logs.

  -f, --force         stop one that is still running first
```

## Examples

```text
$ nautra rm web
web

$ nautra rm -f web
web
```

Every ended run at once: [`nautra prune -f`](prune.md).

## See also

[Background runs](../../manuals/background-runs.md)
