# nautra rename

Give a background run another name.

## Usage

```text
Usage: nautra rename RUN NAME

Gives a background run another name.
```

## Example

```text
$ nautra rename web web-old
$ nautra ps --format '{{.Names}}'
web-old
```

A name is used once, and the run keeps its id.

## See also

[`nautra ps`](ps.md) · [`nautra run`](run.md)
