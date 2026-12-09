# thumbnail

A file converter in Go: it scales a PNG, JPEG or GIF down to fit a square.
An image decoder reads bytes that somebody else made, which is where such
programs go wrong. Here it sees one directory it may read and one it may
write, and nothing else of the machine.

## Build

```bash
bash scripts/build-examples.sh go          # every Go example, to target/wasm/go
```

or this one alone:

```bash
cd examples/go/thumbnail
GOOS=wasip1 GOARCH=wasm go build -o thumbnail.wasm .
```

## Run

```text
$ mkdir -p small
$ nautra run -v ./docs/assets/brand:/in:ro -v ./small:/out \
    target/wasm/go/thumbnail.wasm /in/nautra-symbol.png /out/symbol.png 128
/in/nautra-symbol.png png 1024x1024 -> /out/symbol.png 128x128
```

The output's format follows its name: `.jpg` writes a JPEG, anything else a
PNG. The side is 128 unless given.

## What the run line decides

The pictures are mounted read-only and the results somewhere else, so the
program cannot change what it was given to read:

```text
$ nautra run -v ./docs/assets/brand:/in:ro -v ./small:/out:ro \
    target/wasm/go/thumbnail.wasm /in/nautra-symbol.png /out/symbol.png
thumbnail: open /out/symbol.png: Operation not permitted
```

A path outside the two mounts is not there to open, however it is written:

```text
$ nautra run -v ./docs/assets/brand:/in:ro -v ./small:/out \
    target/wasm/go/thumbnail.wasm /etc/passwd /out/x.png
thumbnail: open /etc/passwd: Bad file number

$ nautra run -v ./docs/assets/brand:/in:ro -v ./small:/out \
    target/wasm/go/thumbnail.wasm /in/../../../README.md /out/x.png
thumbnail: open /in/../../../README.md: Bad file number
```

## As an image

```bash
nautra build -t thumbnail examples/go/thumbnail
nautra run -v ./docs/assets/brand:/in:ro -v ./small:/out thumbnail /in/nautra-symbol.png /out/symbol.png
```

`nautra inspect thumbnail` shows the two directories the image asks for.
Asking opens nothing: they are there only when the run line mounts them.
