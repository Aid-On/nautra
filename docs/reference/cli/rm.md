# nautra rm

Forget background runs and their logs.

## Usage

```text
Usage: nautra rm [-f] RUN…

Forgets background runs that have ended, and their logs.

  -f, --force         stop one that is still running first
  -v, --volumes       accepted: a run keeps no volumes to remove with it
```

## Examples

```text
$ nautra rm web
web

$ nautra rm -f web
web
```

Every ended run at once: [`nautra container prune -f`](system.md).

## See also

[Background runs](../../manuals/background-runs.md)
