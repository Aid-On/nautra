# nautra push

Publish an image to an OCI registry.

## Usage

```text
Usage: nautra push [-q] REGISTRY/NAME[:TAG]

Publishes a stored image to an OCI registry. The image is stored under the
name it is pushed as: `nautra tag app:v1 ghcr.io/you/app:v1` first.

  -q, --quiet         print the name and nothing else
```

## Examples

```text
$ nautra tag upper:v1 ghcr.io/you/upper:v1
$ nautra push ghcr.io/you/upper:v1
The push refers to repository [ghcr.io/you/upper]
v1: digest: sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e size: 712
```

A blob the registry already has is not sent again. A name without a
registry is local and cannot be pushed.

## See also

[Registries](../../manuals/registries.md) · [`nautra login`](login.md) · [`nautra tag`](tag.md)
