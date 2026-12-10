# nautra system

Forget ended runs and remove blobs no image uses, or say what they take.

## Usage

```text
Usage: nautra system prune [-f]
       nautra system df
       nautra system info

`system prune` forgets every background run that has ended, with its log,
and removes every blob no stored image uses. It says what it is about to
remove and asks first.

  -f, --force         do not ask

`nautra container prune` is the ended runs alone, and `nautra image prune`
the blobs alone. `system df` says how much the images and the runs take,
and `system info` is `nautra info`.
```

## Examples

```text
$ nautra system prune
WARNING! This will remove:
  - all stopped containers: 2 ended runs
  - all dangling images: 0 blobs no image uses

Are you sure you want to continue? [y/N] y
Deleted Containers:
3f9a1c2b7d10
8e04b5a61c2f

Total reclaimed space: 0B

$ nautra system df
TYPE           TOTAL  ACTIVE  SIZE     RECLAIMABLE
Images         3      1       4.25MB   0B
Containers     2      1       0B       0B
Local Volumes  0      0       0B       0B
Build Cache    0      0       0B       0B
```

`nautra container prune -f` forgets the ended runs alone, and `nautra image
prune -f` removes the blobs alone. A run that is still running is never
touched. Removing a run removes its log.

## See also

[`nautra rm`](rm.md) · [`nautra rmi`](rmi.md) · [`nautra info`](info.md)
