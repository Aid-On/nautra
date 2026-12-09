# nautra tag

Give a stored image another name.

## Usage

```text
Usage: nautra tag SOURCE NAME

Gives a stored image another name. Naming it REGISTRY/NAME[:TAG] is how an
image is made ready to push.
```

## Examples

```text
$ nautra tag upper:v1 ghcr.io/you/upper:v1
ghcr.io/you/upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
```

Both names are the same image and share its blobs. A new name cannot carry
a digest: a digest is what an image has, not what it is called.

## See also

[`nautra push`](push.md) · [Images](../../manuals/images.md)
