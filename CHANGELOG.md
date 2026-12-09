# Changelog

What a person using nautra would notice, newest first. A change that breaks
a command line, a file's format or the store on disk is marked **Breaking**.
Releases before this file was started are described on the
[releases page](https://github.com/Aid-On/nautra/releases).

## Unreleased

### Added

- The permissions an Almide artifact declares are shown by `nautra inspect`
  and compared with the grants of each run: nautra says on stderr which
  grants are wider than the declaration and which declared places the run
  leaves closed, and records the comparison in the audit. `nautra run
  --declared-only` refuses a run that is wider, or an image that declares
  nothing. The declaration grants nothing
  ([ADR-0005](docs/adr/0005-declared-permissions.md)).
- `nautra login REGISTRY` and `nautra logout REGISTRY`. A login is stored
  for one registry, after that registry has taken it, in
  `$NAUTRA_HOME/auth.json`, readable by its owner alone, and is offered to
  that registry only. The password is read from stdin (`--password-stdin`)
  or from `NAUTRA_PASSWORD`, never from the command line.
  `NAUTRA_USERNAME` and `NAUTRA_PASSWORD`, when both are set, are still used
  for one command, in place of a stored login.
- `nautra kill [-s SIGNAL] RUN…`, `nautra wait RUN…`, `nautra start RUN…`
  and `nautra restart [-t DURATION] RUN…` for background runs. A run is
  started again with the line it was first started with, from the directory
  it was started in.
- `nautra prune [-f]`: forgets every ended run and removes every blob no
  image uses. Without `-f` it says what would go.
- `nautra inspect RUN` shows a background run, and `nautra inspect --json`
  gives an image, a file, a record or a run as one JSON object.
- `nautra ps -q` and `nautra images -q` print ids and names alone; `--json`
  (or `--format json`) prints one JSON object to a line.
- `nautra logs -n LINES` (or `--tail LINES`).
- `nautra run --env-file FILE`: one `-e` for each line of the file.
- `nautra help COMMAND`, and a usage of its own for every command.
- `scripts/install.sh`: installs a release for this machine after checking
  it against the release's checksum list.
- Examples in Go and Rust under [`examples/`](examples/README.md): a filter,
  a file converter, an embedded key-value database, SQL over CSV files, an
  HTTP service that keeps its state in one directory, and three tools
  published over MCP. Each has a README with the run line it needs, and the
  integration suite runs every one. `bash scripts/build-examples.sh go rust`
  builds them.
- Documentation, in [docs/](docs/README.md).

### Changed

- `nautra COMMAND --help` prints that command's usage, where it printed the
  overview.
- **Breaking.** `nautra images` refuses a word it does not know, where it
  ignored whatever followed it: `nautra images app` listed every image, and
  now says that `images` takes no name. Every command that takes options
  refuses one that is not its own.
- An option or a command of the container tools that has nothing to stand
  for here (`-it`, `--privileged`, `exec`, `compose` and others) is refused
  with what there is instead.
- An image named `docker.io/NAME` is asked for at Docker Hub's registry
  host, and a one-word name there under `library/`. Before, the name was
  sent to `docker.io` itself, which is not a registry.
- A refusal by a registry names `nautra login REGISTRY`.
- `nautra images` shows when an image built by another tool was created,
  from its config.
- `nautra ps` shows where a background run with `[invoke]` listens.
- A background run's record (`runs/ID/run.json`) also holds `line` and
  `cwd`. A record without them is still read; such a run cannot be started
  again.

### Fixed

- Names given to images by several nautras at the same moment were lost:
  each read the store's index, changed it and wrote it back, and the last
  one's index was the one that stayed. One nautra now changes the index at
  a time.
- `rmi` in one nautra could remove a blob another was in the middle of
  writing, or the blobs of an image whose name was about to be given,
  leaving a name that pointed at nothing. A blob that is being written is
  left alone, and a name is given only to an image that is all there.
