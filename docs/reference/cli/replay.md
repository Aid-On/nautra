# nautra replay

Run a recorded run again; nothing is sent.

## Usage

```text
Usage: nautra replay FILE

Runs a recorded run again from FILE (written by `run --record FILE`). Every
exchange is answered from the record: nothing is sent, no tool is started,
no secret is needed. A run of a Linux image is replayed whole, its clock and
random numbers too, and writes to no shared directory. Exit code 3 if the
workload asks for anything the record does not have next. Run it from the
directory the record was made in.
```

## Examples

```text
$ nautra run --record run.record -f nautra.toml "What does the note say?"
The note says: THE TIDE IS IN

$ nautra replay run.record
The note says: THE TIDE IS IN
nautra: the run matches its record: 5 exchange(s) replayed, nothing sent
```

## See also

[Record, replay, resume](../../manuals/record-replay.md) · [`nautra inspect`](inspect.md)
