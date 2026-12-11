# nautra diff

Show the changes to staged directories that wait.

## Usage

```text
Usage: nautra diff [RUN]

Shows what a run changed in the directories it was given as staged
(`-v DIR:/work:staged`), and that is not in them yet: A is added, C is
changed, D is gone. A change that cannot go back as it is says why.
Without RUN, lists the runs whose changes wait.
```

## Examples

```text
$ nautra run -v ./project:/work:staged agent.wasm
nautra: 3 changes waiting. See them: nautra diff 3f9a1c07be52   Keep: nautra apply 3f9a1c07be52   Drop: nautra discard 3f9a1c07be52

$ nautra diff 3f9a1c07be52
C ./project/README.md
A ./project/src/new.rs
D ./project/src/old.rs

$ nautra diff
ID            IMAGE       STARTED               CHANGES
3f9a1c07be52  agent.wasm  2026-12-11T01:20:07Z  3
```

The copy is an ordinary directory, so any program shows what changed inside a
file:

```text
$ diff -ru ./project ~/.nautra/staged/3f9a1c07be52/0/tree
```

## See also

[Storage](../../manuals/storage.md#a-directory-whose-changes-wait)
