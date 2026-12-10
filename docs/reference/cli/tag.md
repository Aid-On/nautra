# nautra tag

Give a stored image another name.

## Usage

```text
Usage: nautra tag SOURCE NAME

Gives a stored image another name, and says nothing when it has. SOURCE is
a name or an id. Naming an image REGISTRY/NAME[:TAG] is how it is made
ready to push.
```

## Examples

```text
$ nautra tag upper:v1 ghcr.io/you/upper:v1
$ nautra tag 1c3ac94c0743 upper:latest
```

It says nothing when it has done it. Both names are the same image and
share its blobs. A new name cannot carry a digest: a digest is what an
image has, not what it is called.

## See also

[`nautra push`](push.md) · [Images](../../manuals/images.md)
