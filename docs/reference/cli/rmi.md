# nautra rmi

Remove stored images.

## Usage

```text
Usage: nautra rmi [-f] IMAGE…

Removes names from the local store, and every blob no name reaches any
more. It prints `Untagged:` for each name, and `Deleted:` for an image
that has no name left. Exit code 1 if a name was not stored.

  -f, --force         remove every name of an image that is named by its
                      id and has several
      --no-prune      leave the blobs no name reaches any more
```

## Examples

```text
$ nautra rmi hello:v1
Untagged: hello:v1
```

A name is removed, not an image: while another name points at the same
image, its blobs stay.

## See also

[`nautra system prune`](system.md) · [`nautra images`](images.md)
