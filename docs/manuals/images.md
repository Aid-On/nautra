# Images

An image is one `.wasm` binary and a description of it. It is a standard
OCI image: any OCI registry stores it, and its shape is the one the CNCF
[Wasm OCI Artifact](https://tag-runtime.cncf.io/wgs/wasm/deliverables/wasm-oci-artifact/)
layout describes.

## Names

```text
[REGISTRY/]NAME[:TAG][@DIGEST]
```

| | |
|---|---|
| `app` | local, tag `latest` |
| `app:v1` | local |
| `team/app:v1` | local: a path without a registry |
| `ghcr.io/you/app:v1` | in a registry |
| `localhost:5000/app:v1` | in a registry on this machine |
| `ghcr.io/you/app@sha256:…` | pinned to a digest |

The first part is a registry when it looks like a host: `localhost`, or
anything with a dot or a port. A name without a registry is local and is
never sent anywhere; nautra has no default registry. Names are lowercase
letters, digits, `.`, `_`, `-` and `/`.

A digest pins harder than a tag: a name that carries one is the image with
exactly those bytes, whatever a tag is moved to later.

## Building

`nautra build` packages a binary that already exists. It does not compile
anything and runs no steps.

Straight from a file:

```text
$ nautra build -t hello:v1 hello.wasm
hello:v1  sha256:17b567027e03233c3d8dfc188f36f069794e3cd8b72467fb51795a6404d3d9ba
```

Or from a directory that holds a `Nautrafile`, which says what else the
image should carry:

```toml
wasm = "app.wasm"
description = "Uppercases /data/in.txt into /data/out.txt"

[run]
args = ["/data/in.txt", "/data/out.txt"]

[run.env]
LOG_LEVEL = "info"

[wants]                     # what a run needs to be granted
mounts = ["/data"]
net = ["api.example.com:443"]
env = ["API_TOKEN"]
```

```text
$ nautra build -t upper:v1 .
upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
```

| | |
|---|---|
| `wasm` | the binary, relative to the Nautrafile |
| `description` | one line for whoever inspects the image |
| `[run] args` | the arguments a run gets when its line gives none |
| `[run.env]` | variables the workload starts with; a run's `-e` of the same name replaces one |
| `[wants]` | what the author says a run needs: guest directories, destinations, variable names, the ports it has |

A key nautra does not know is an error, so a typo cannot silently drop a
setting. Every key is in the [Nautrafile reference](../reference/nautrafile.md).

`-t` may be given more than once to give the image several names. With
`SOURCE_DATE_EPOCH` set, the same inputs build the same digest.

## What an image asks for is not what it gets

`[wants]` is a statement by the image's author, not a permission. Nautra
shows it, on `inspect` and on a `run` that does not grant it, and never
opens anything because an image asked.

```text
$ nautra run upper:v1
nautra: this image asks for grants this run does not give: -v <dir>:/data  --allow-net api.example.com:443  -e API_TOKEN
```

## Inspecting

```text
$ nautra inspect upper:v1
name      upper:v1
digest    sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
wasm      sha256:dc709fa46d04093fce3fd61aa8bfb6713734e7b65035922aeaf57b0d68ea1c47
kind      module
size      20.6 kB
reach     files, environment
created   2026-12-09T09:41:38Z
about     Uppercases /data/in.txt into /data/out.txt
args      /data/in.txt, /data/out.txt
asks for  -v <dir>:/data
```

`reach` is read from the binary's imports. It is the outer bound of what the
workload can ever use: a binary that does not import sockets cannot reach
the network, whatever it is granted. `kind` is `module` for a core module
and `component` for a component.

A binary built by [Almide](https://github.com/almide/almide) also carries
the permissions its compiler checked it against, and `inspect` shows them as
`declared`:

```text
$ nautra inspect declared.wasm
file      declared.wasm
kind      module
size      18.3 kB
reach     files, environment
declared  almide 0.71.0, manifest sha256:e5cb6b775027
          Env.read  GREETING
          FS.read   /data
          IO.stdout
```

An image thus says three things about running it, and none of them opens
anything: `reach`, written by the toolchain as the binary's own imports;
`declared`, written by the Almide compiler after its check passed; and
`asks for`, written by whoever built the image. See
[Grants](grants.md#what-an-almide-artifact-declares).

`nautra inspect --format json` gives the same as one JSON object, with the
binary's imports and exports listed. `inspect` also reads a `.wasm` file
that is not an image yet.

Text that came from an image is stripped of control characters before it is
printed, so an image cannot steer your terminal.

## Listing, naming, removing

```text
$ nautra images
NAME      DIGEST        KIND    SIZE     CREATED
hello:v1  17b567027e03  module  4.2 kB   2026-12-09T09:30:33Z
upper:v1  1c3ac94c0743  module  20.6 kB  2026-12-09T09:41:38Z
```

| | |
|---|---|
| `nautra images [-q] [--json]` | list; `-q` prints only the names |
| `nautra tag SOURCE NAME` | give a stored image another name |
| `nautra rmi IMAGE…` | remove names, and the blobs nothing refers to any more |
| `nautra image prune [-f]` | remove every blob no name refers to |

Two names for the same image share its blobs. Removing one name leaves the
image; removing the last removes the blobs.

## The store

Images live in `~/.nautra/store` (under `NAUTRA_HOME` when it is set), as a
standard [OCI image layout](https://github.com/opencontainers/image-spec/blob/main/image-layout.md):

```text
store/oci-layout
store/index.json            one entry per stored name
store/blobs/sha256/<hex>    manifests, configs and Wasm binaries
```

**Every blob is checked against its digest each time it is read.** A binary
that changed on disk is refused, not run:

```text
$ nautra run upper:v1
nautra: blob sha256:dc70… is corrupt: its contents no longer match its digest
```

Several nautras may use the store at once. One changes the index at a time,
so names given side by side are all kept.

## What is in an image

| Part | Media type |
|---|---|
| manifest | `application/vnd.oci.image.manifest.v1+json` |
| config | `application/vnd.wasm.config.v0+json` |
| the one layer | `application/wasm` |

Nautra's own data (the default arguments and environment, and `[wants]`)
travels in one manifest annotation, `dev.nautra.config`. Tools that do not
know it ignore it, and an image that has none asks for nothing.

## See also

- [Registries](registries.md)
- [`nautra build`](../reference/cli/build.md), [`nautra inspect`](../reference/cli/inspect.md)
- [ADR-0001 §1 and §5](../adr/0001-foundations.md)
