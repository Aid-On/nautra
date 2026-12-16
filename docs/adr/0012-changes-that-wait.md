# ADR-0012: Changes that wait

Status: proposed, 2026-12-11. Issue: [#76](https://github.com/nautrahq/nautra/issues/76)

A directory was either read-only or written to directly. An agent that may
edit a project edited the project. `-v DIR:/work:staged` is the case between:
the workload works on a copy, and somebody looks before it counts.

```text
nautra run -v .:/work:staged agent.wasm
nautra diff RUN
nautra apply RUN        # or: nautra discard RUN
```

## 1. A copy, not a layer

The other way is a layer: reads fall through to the directory, writes go
aside, and what is removed is remembered. It costs nothing to start, and it
has to be written into whatever serves files to a workload, which here is two
things, wasmtime's WASI for Wasm and the 9P server for Linux. Each would have
to answer every request from two places and never be wrong about which.

A copy is an ordinary directory. Neither engine knows about it, any program
can look at it, and what the workload sees is what it wrote. It costs the time
to copy. On APFS that is one call and no space; on Btrfs and XFS the space is
shared; on ext4 it is a real copy, and a large tree takes a while.

## 2. What changed is worked out at the end

After the copy is made, each file's inode, size and time of last change are
written down. The system sets that time itself and no program can set it back,
so a file with the same three was not written to. Only the others are
compared, byte by byte, with the directory here. A file written with what was
in it is not a change.

Nothing is worked out during the run, so a run that is killed leaves its
changes to look at like any other.

## 3. What changed here in the meantime wins

The directory is listed before it is copied. A change goes back only where
the directory is still as it was then. If one cannot, none does: half of an
edit is worse than none, and the copy is there to take from by hand. There is
no option to write over.

## 4. What a workload left is not trusted

The copy holds whatever the workload put there. Applying follows no symbolic
link on either side and walks each path from the directory's own handle. A
link that leads out of the directory is refused, and modes lose their
set-user-id, set-group-id and sticky bits. Names are printed without control
characters.

This does not make the changes safe to run. A hook in `.git` or a line in a
build file is an ordinary change, shown like the others.

## 5. Nothing is asked

There is no question at the end of a run. A background run and a run in CI
have nobody to ask, and the answer may need more than the moment a prompt
gives it.

## 6. What it does not do

- Parts of the changes cannot be applied; take them from the copy.
- Tools, checks and native commands have no staged directories. They would
  need the same copy as the workload they belong to, and an order among them.
- Copies are not removed by `system prune`: they hold work nobody looked at.
