# Storage

A workload has no filesystem. There is no root directory with an operating
system in it, no `/tmp`, no home, and nothing the image brought. A directory
exists for the workload only when a run gives it one.

## Mounting a directory

```text
-v HOST_DIR:GUEST_DIR[:ro|:staged]
```

`HOST_DIR` is a directory on this machine. `GUEST_DIR` is where the workload
sees it, as an absolute path. The workload reads and writes there unless the
mount ends in `:ro`.

```text
$ nautra run files.wasm /data/in.txt /data/out.txt
Error: fs.read_text("/data/in.txt"): Bad file descriptor (os error 9)

$ nautra run -v ./data:/data files.wasm /data/in.txt /data/out.txt
copied 5 characters from /data/in.txt to /data/out.txt

$ nautra run -v ./data:/data:ro files.wasm /data/in.txt /data/out.txt
Error: fs.write_text("/data/out.txt"): Operation not permitted (os error 1)
```

A run may have several mounts. Each is one directory:

```bash
nautra run -v ./config:/etc/app:ro -v ./state:/var/lib/app app.wasm
```

## What a mount is, and is not

- It is a **directory**. A single file is not mounted; put it in a
  directory and mount that. A host path that is not a directory is refused
  before the run starts.
- It is the host directory itself, not a copy, unless it is
  [staged](#a-directory-whose-changes-wait). What the workload writes is
  on the host when it has written it, and stays after the run.
- It cannot be climbed out of. A path that leaves the mount with `..`, or
  through a symbolic link that points outside it, is refused.
- There are no named volumes and no anonymous ones. `-v /data` on its own
  is a mistake and is refused.

## Reading only

`:ro` is for anything the workload should see and not change:
configuration, input data, a source tree it is asked to review. A workload
under `:ro` can open and read files, and every write, rename and delete
fails.

A directory that is not mounted is not read-only: it is not there. There is
nothing to protect with a read-only root, because there is no root.

## A directory whose changes wait

An agent that edits a project is easier to trust when you see what it did
before it is done. `:staged` gives the workload a copy of the directory. It
reads and writes there as it would with the directory itself.

```text
$ nautra run -v ./project:/work:staged agent.wasm
nautra: 3 changes waiting. See them: nautra diff 3f9a1c07be52   Keep: nautra apply 3f9a1c07be52   Drop: nautra discard 3f9a1c07be52
```

- The directory here does not change until `nautra apply`, however the run
  ends, and nothing is asked in the middle of it. It works for a background
  run and in CI.
- A file you changed in the meantime is not written over. `apply` then says
  which and applies nothing.
- What goes back are files, directories and links, with their modes. A link
  that leads out of the directory does not, and neither do the set-user-id
  bits. Times and owners are those of a file written now.
- Look at what it changed in `.git/hooks`, build files and scripts as you
  would at any code you are about to run: those run as you.
- Everything in the directory is copied, whatever `.gitignore` says. On macOS
  a copy on the same disk shares its space with the original until one of the
  two changes. On Linux that is so on Btrfs and XFS, and elsewhere the copy
  takes the time and the room of the files.
- Only the workload of a run has staged directories, and not its tools, its
  checks or a native command.
- A copy stays until it is applied or discarded, also after `nautra rm`.
  `nautra diff` lists them.

## Files an image needs

An image is one binary and carries no files. What a workload needs at run
time comes one of two ways:

- compiled into the binary (an embedded template, a table, a default
  configuration);
- in a directory the run mounts, which the image can ask for by naming the
  guest path in `[wants] mounts` of its
  [Nautrafile](../reference/nautrafile.md).

## Scratch space

A workload that needs a place to write temporary files is given one like any
other directory:

```bash
scratch=$(mktemp -d)
nautra run -v "$scratch:/tmp" app.wasm
rm -r "$scratch"
```

## Where nautra keeps its own files

Nautra's own state is under `~/.nautra`, or the directory `NAUTRA_HOME`
names:

| | |
|---|---|
| `store/` | images: an [OCI image layout](https://github.com/opencontainers/image-spec/blob/main/image-layout.md) |
| `runs/ID/` | a background run: `run.json`, `log`, and `exit` once it has ended |
| `cache/compiled/` | each guest's compiled code, so that it starts at once the next time ([ADR-0009](../adr/0009-compiled-code-kept.md)); `nautra builder prune` empties it |
| `auth.json` | registry logins |

Nothing of it is visible to a workload. `nautra system prune -f` removes ended
runs and blobs no image uses; see [Images](images.md#the-store).

## See also

- [Grants](grants.md)
- [`nautra run`](../reference/cli/run.md)
