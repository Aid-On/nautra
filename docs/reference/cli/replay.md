# nautra replay

Run a recorded run again; nothing is sent.

## Usage

```text
Usage: nautra replay FILE

Runs a recorded run again from FILE (written by `run --record FILE`). Every
exchange, the clock, random numbers and stdin come from the record: nothing
is sent, no tool is started, no secret is needed. Exit code 3 if the workload
asks for anything the record does not have next, or if its output or exit code
is another. A Wasm workload uses shared directories as they are now; a Linux
image is given them from the record, and writes to none. Run it from the
directory the record was made in.
```

## Examples

```text
$ nautra run --record run.record -f nautra.toml "What does the note say?"
The note says: THE TIDE IS IN

$ nautra replay run.record
The note says: THE TIDE IS IN
nautra: the run matches its record, and wrote the same: 5 exchange(s) replayed, nothing sent
```

## See also

[Record, replay, resume](../../manuals/record-replay.md) · [`nautra inspect`](inspect.md)
