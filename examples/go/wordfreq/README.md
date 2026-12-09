# wordfreq

A filter in Go: the most frequent words of the text on stdin. It shows the
smallest run line there is for a program that reads something. `-i` gives it
stdin, and it is given nothing else.

## Build

```bash
bash scripts/build-examples.sh go          # every Go example, to target/wasm/go
```

or this one alone, with nothing but Go 1.21 or newer:

```bash
cd examples/go/wordfreq
GOOS=wasip1 GOARCH=wasm go build -o wordfreq.wasm .
```

## Run

```text
$ echo "the tide is in, the tide is out, the tide is in" | nautra run -i target/wasm/go/wordfreq.wasm 3
     3  is
     3  the
     3  tide
```

Without `-i` a workload's stdin is closed, and the program says so:

```text
$ nautra run target/wasm/go/wordfreq.wasm 3 < README.md
wordfreq: no text on stdin (a run reads stdin only with -i)
```

## As an image

```bash
nautra build -t wordfreq examples/go/wordfreq
nautra run -i wordfreq 3 < README.md
```
