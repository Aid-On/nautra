# Exit codes

## `nautra run`

The workload's own exit code is passed through. A program that exits with 3
makes `nautra run` exit with 3.

Nautra adds these:

| Code | Means |
|---|---|
| 0 | the workload ended and said it succeeded |
| 3 | a replay left its record: the workload asked for something the record does not have next |
| 4 | the run ended, and a finish check did not accept its work |
| 124 | the run passed its `--timeout` |
| 125 | nautra refused the run or could not start it: an option that is not one, an image that is not there, a mount that is not a directory, a run wider than its image declares under `--declared-only` |
| 134 | the workload trapped: it ran into something a Wasm program cannot do, such as an out-of-bounds access or `unreachable` |
| 137 | the run used up its `--fuel` |

125, 124 and 137 are the codes the tools nautra sits beside use for the same
things. A workload may exit with one of these numbers itself. When nautra is
the one saying it, there is a line on stderr that starts with `nautra:`.

A component built for WASI 0.2 can only say whether it succeeded: its exit
code is 0 or 1, whatever number the program gave. A core module (WASI
preview 1) passes its number through.

A run that is ended by a signal ends as any process does: the shell reports
130 for Ctrl-C and 143 for SIGTERM.

## Other commands

| Code | Means |
|---|---|
| 0 | done |
| 1 | done in part: `rmi` of a name that was not stored, `stop` or `kill` of a run that was not running, `logout` with no login to forget |
| 125 | refused, or failed: the message on stderr says why |

`nautra run -d` exits with 0 once the run is started, and with the run's own
exit code when it ended at once.

`nautra wait` prints each run's exit code and itself exits with 0.

## See also

- [`nautra run`](cli/run.md)
- [Record, replay, resume](../manuals/record-replay.md)
