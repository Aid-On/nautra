# nautra build

Package a `.wasm` file as an image.

## Usage

```text
Usage: nautra build [-q] [-t NAME]… [-f Nautrafile] [PATH]

Packages one .wasm file as an image in the local store, and prints each
name with the image's digest.

  PATH                a directory holding a Nautrafile (default: .), or a .wasm file
  -t, --tag NAME      a name for the image, [REGISTRY/]NAME[:TAG]; may be given again
  -f, --file FILE     the Nautrafile, when it is not PATH/Nautrafile
  -q, --quiet         print the image's digest and nothing else

--no-cache, --pull, --rm and --platform wasi/wasm are accepted and change
nothing: there is no cache, no base image, and one platform.

A Nautrafile is TOML: wasm = "app.wasm", description = "…", [run] args and
[run.env], and [wants] mounts, net, env: what a run needs to be granted,
which is shown and never applied. With SOURCE_DATE_EPOCH set, the same
inputs build the same digest.
```

## Description

`build` packages a binary that already exists. It compiles nothing and runs
no steps. The image goes into the local store under each `-t` name; without
one it is stored with no name and only its digest is printed.

## Examples

From a directory with a [Nautrafile](../nautrafile.md):

```text
$ nautra build -t upper:v1 .
upper:v1  sha256:1c3ac94c0743ccd08b2be77d3bf610cab3e1c9abc8a4eca0729e45db3941557e
```

Straight from a file, under two names:

```bash
nautra build -t hello:v1 -t ghcr.io/you/hello:v1 hello.wasm
```

The same digest every time:

```bash
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) nautra build -t app:v1 .
```

## See also

[Images](../../manuals/images.md) · [Nautrafile](../nautrafile.md)
