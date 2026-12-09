# nautra wait

Wait for background runs to end.

## Usage

```text
Usage: nautra wait RUN…

Waits until background runs have ended, and prints each one's exit code,
or `stopped` for one that was ended from outside.
```

## Examples

```text
$ nautra run -d --name job job.wasm
0c5d1a3e9b7f
$ nautra wait job
0
```

In a script, a job's result is its exit code:

```bash
nautra run -d --name job job.wasm
test "$(nautra wait job)" = 0 || nautra logs job
```

## See also

[Exit codes](../exit-codes.md)
