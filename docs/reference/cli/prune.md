# nautra prune

Forget ended runs and remove blobs no image uses.

## Usage

```text
Usage: nautra prune [-f]

Forgets every background run that has ended, with its log, and removes
every blob no stored image uses. Without -f it only says what would go.

  -f, --force         remove them
```

## Examples

```text
$ nautra prune
would remove 2 ended runs (web, quick) and 0 unused blobs
run `nautra prune -f` to remove them

$ nautra prune -f
removed 2 ended runs and 0 unused blobs
```

A run that is still running is never touched. Removing a run removes its
log.

## See also

[`nautra rm`](rm.md) · [`nautra rmi`](rmi.md)
