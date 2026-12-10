# nautra inspect

Say what an image, a `.wasm` file, a record or a background run is.

## Usage

```text
Usage: nautra inspect [--format json] IMAGE|FILE.wasm|RECORD|RUN

Says what something is, without running it: a stored image (its digest,
what it can reach, what it asks to be granted), a .wasm file, a record
written by `run --record`, or a background run.

  -f, --format json   the whole of it, as one JSON object
      --type TYPE     image or container, as Docker asks; nautra tells
                      them apart itself

`reach` is read from the binary's imports: the outer bound of what it can
ever use, whatever it is granted.
```

## Description

`inspect` looks at one thing and runs nothing. It decides what it was given
in this order: a record written by `run --record`, a file, an image in the
store, a background run.

## Examples

An image:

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

A file that is not an image yet. This one was built by Almide, so it also
says which permissions its compiler checked it against:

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

A background run:

```text
$ nautra inspect web
run       web
id        19ec81a36e02
image     web.wasm
status    running
pid       26250
port      127.0.0.1:8080
started   2026-12-09T09:30:34Z
line      -p 8080:80 web.wasm
in        /home/you/project
log       /home/you/.nautra/runs/19ec81a36e02/log
```

As JSON, with the binary's imports and exports:

```bash
nautra inspect --format json upper:v1 | jq .reach
```

## See also

[Images](../../manuals/images.md) · [Record, replay, resume](../../manuals/record-replay.md)
