# nautra pull

Fetch an image from an OCI registry.

## Usage

```text
Usage: nautra pull [-q] REGISTRY/NAME[:TAG][@DIGEST]

Fetches an image from an OCI registry into the local store, and prints its
digest, whether it was new, and its name. Everything is checked against
its digest before it is stored, and an image with no Wasm layer (a Linux
container image) is refused. `run` pulls an image that names a registry
and is not stored yet; `pull` fetches it again, for a tag that has moved.

  -q, --quiet         print the name and nothing else
      --platform wasi/wasm   accepted: it is the one platform there is
```

## Examples

```text
$ nautra pull ghcr.io/you/upper:v1
pulling ghcr.io/you/upper:v1
Digest: sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
Status: Downloaded newer image for ghcr.io/you/upper:v1
ghcr.io/you/upper:v1
```

Pinned to a digest:

```bash
nautra pull ghcr.io/you/upper@sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
```

A Linux container image is refused:

```text
$ nautra pull docker.io/alpine
pulling docker.io/alpine:latest
nautra: this image is published for amd64, unknown, arm, arm64, 386, ppc64le, riscv64, s390x, not for WebAssembly
```

## See also

[Registries](../../manuals/registries.md) · [`nautra login`](login.md)
