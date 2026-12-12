# nautra apply

Put a run's changes in the directories they are for.

## Usage

```text
Usage: nautra apply RUN…

Puts the changes a run made to its staged directories in the directories
themselves. When one of them cannot go back, because something changed here
since the run began or it is a link that leads out of the directory, none is
applied, and the reasons are shown.
```

## Examples

```text
$ nautra apply 3f9a1c07be52
3f9a1c07be52: 3 changes applied
```

A file that was changed here while the run went on is not written over, and
then nothing else is applied either:

```text
$ nautra apply 3f9a1c07be52
nautra: nothing was applied. These cannot go back as they are:
/home/me/project/README.md: it was changed here since the run began
The copy is in /home/me/.nautra/staged/3f9a1c07be52, to take from by hand
```

## See also

[Storage](../../manuals/storage.md#a-directory-whose-changes-wait)
