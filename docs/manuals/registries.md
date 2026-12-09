# Registries

An image moves through any registry that speaks the OCI Distribution API:
the same registries that hold container images.

```bash
nautra build -t ghcr.io/you/app:v1 .
nautra push ghcr.io/you/app:v1
nautra run ghcr.io/you/app:v1          # pulled on first use
nautra pull ghcr.io/you/app@sha256:…   # pinned to a digest
```

## No default registry

A name without a registry (`app:v1`) is local. Nautra never guesses where an
unqualified name might live, so it never contacts a registry you did not
name:

```text
$ nautra pull hello
pulling hello:latest
nautra: 'hello:latest' names no registry: write it as REGISTRY/NAME, for example ghcr.io/you/hello
```

A default registry would decide where a bare name resolves, which is how
the wrong `app` from a public namespace ends up running. Here the registry
is always on the line.

Docker Hub is named `docker.io`: `docker.io/you/app:v1`.

## Pushing

An image is pushed under the name it is stored as, so it is named for its
registry first:

```text
$ nautra tag upper:v1 ghcr.io/you/upper:v1
ghcr.io/you/upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e

$ nautra push ghcr.io/you/upper:v1
ghcr.io/you/upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e  (2 blobs uploaded)
```

A blob the registry already has is not sent again, and each blob is checked
against its digest before it leaves.

## Pulling

`nautra run` pulls an image that names a registry and is not in the store
yet. After that the stored image is used, and nothing is contacted:

```text
$ nautra run ghcr.io/you/upper:v1
pulling ghcr.io/you/upper:v1
…
```

`nautra pull` fetches it again. That is how a tag that has moved is
followed: a stored `:latest` stays what it was until it is pulled again.

Everything pulled is hashed and compared with the digest that named it
before it enters the store. An image published for several platforms is
read for its WebAssembly entry. An image with no Wasm layer is refused:

```text
$ nautra pull docker.io/alpine
pulling docker.io/alpine:latest
nautra: this image is published for amd64, unknown, arm, arm64, 386, ppc64le, riscv64, s390x, not for WebAssembly
```

## Pinning to a digest

A tag is a name someone can move. A digest is the image:

```bash
nautra run ghcr.io/you/app@sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
```

A manifest that arrives under a digest and does not hash to it is refused.
Use a digest wherever a run must be the same run tomorrow: in a
`nautra.toml`, in a service's unit file, in CI.

## Logins

A registry that asks who you are is answered with a login stored for that
registry:

```text
$ echo "$TOKEN" | nautra login -u you --password-stdin ghcr.io
logged in to ghcr.io as you

$ nautra logout ghcr.io
logged out of ghcr.io
```

- The password is read from stdin, or from `NAUTRA_PASSWORD`. It is never an
  argument, where it would be left in the shell's history and shown to every
  user of the machine. A registry token works as the password, and is the
  better thing to use.
- The registry is asked whether it takes the login **before** it is stored.
  A wrong password is refused and nothing is written. A registry that asks
  nobody for a login cannot be asked about yours: it is stored, and nautra
  says that it was not checked.
- A login is offered to the registry it was stored for and to no other. It
  goes to the registry itself and to the place the registry names for
  tokens, and to that only over https (or on this machine). It does not go
  with a download the registry redirects elsewhere, or with an upload the
  registry sends to another host: if that host asks for a login, the push
  stops.
- Logins are kept in `~/.nautra/auth.json`, readable by you alone. They are
  encoded as base64, as Docker's `config.json` keeps them, and are **not
  encrypted**: anyone who can read your files can read them. There are no
  credential helpers yet.

For one command, a login can come from the environment instead. When both
are set, `NAUTRA_USERNAME` and `NAUTRA_PASSWORD` are used in place of a
stored login:

```bash
NAUTRA_USERNAME=you NAUTRA_PASSWORD="$TOKEN" nautra push ghcr.io/you/app:v1
```

That is the form for CI, where there is no home directory worth keeping.

## A registry on this machine

A registry at `localhost`, `127.0.0.1` or `[::1]` is spoken to in plain
HTTP. Every other registry is HTTPS, and there is no option to turn that
off.

```bash
docker run -d -p 127.0.0.1:5000:5000 registry:2
nautra push localhost:5000/app:v1
```

## What has been tried

| Registry | Pull | Push |
|---|---|---|
| `registry:2` (the reference implementation) | in CI, on every change | in CI, on every change |
| GitHub Container Registry (`ghcr.io`) | by hand, a public Wasm image without a login | not yet |
| Docker Hub (`docker.io`), Quay, Amazon ECR Public, Google (`gcr.io`), Microsoft (`mcr.microsoft.com`), `registry.k8s.io` | by hand: the token exchange and the manifest, up to the refusal of a Linux image | not yet |

## When it fails

| Message | Meaning |
|---|---|
| `names no registry` | the name is local; write `REGISTRY/NAME` |
| `the registry asks for a login` | it answers nobody without one: `nautra login REGISTRY` |
| `the registry rejected the login` | the user or the password is wrong, or the token has expired |
| `access denied (403)` | the login is right and may not do this: check the token's scopes and the repository's permissions |
| `sent the upload … to HOST, which asks for a login` | the registry keeps uploads on another host that wants a login of its own; yours is not given to it |
| `as the place to ask for a token, which is not https` | the registry's token service is in plain http on another machine; a login is not sent there |
| `not found` | no such repository or tag, as far as this login can see |
| `not a WebAssembly image`, `published for …, not for WebAssembly` | it is a Linux container image |
| `arrived with different contents; refusing it` | what came is not what the digest names |
| `cannot reach HOST` | no connection: the name, the network, a proxy |

## See also

- [Images](images.md)
- [`nautra login`](../reference/cli/login.md), [`nautra pull`](../reference/cli/pull.md), [`nautra push`](../reference/cli/push.md)
- [ADR-0001 §4](../adr/0001-foundations.md): no default registry
