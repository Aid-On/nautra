# nautra push

Publish an image to an OCI registry.

## Usage

```text
Usage: nautra push REGISTRY/NAME[:TAG]

Publishes a stored image to an OCI registry. The image is stored under the
name it is pushed as: `nautra tag app:v1 ghcr.io/you/app:v1` first.
```

## Examples

```text
$ nautra tag upper:v1 ghcr.io/you/upper:v1
$ nautra push ghcr.io/you/upper:v1
ghcr.io/you/upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e  (2 blobs uploaded)
```

A blob the registry already has is not sent again:

```text
$ nautra push ghcr.io/you/upper:v1
ghcr.io/you/upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e  (0 blobs uploaded)
```

A name without a registry is local and cannot be pushed.

## See also

[Registries](../../manuals/registries.md) · [`nautra login`](login.md) · [`nautra tag`](tag.md)
