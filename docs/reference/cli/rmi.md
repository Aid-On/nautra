# nautra rmi

Remove stored images.

## Usage

```text
Usage: nautra rmi IMAGE…

Removes names from the local store, and every blob no name reaches any
more. Exit code 1 if a name was not stored.
```

## Examples

```text
$ nautra rmi hello:v1
removed hello:v1
```

A name is removed, not an image: while another name points at the same
image, its blobs stay.

## See also

[`nautra prune`](prune.md) · [`nautra images`](images.md)
