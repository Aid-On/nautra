# ADR-0009: A guest's compiled code is kept

Status: accepted, 2026-12-10

A run compiled its guest every time it started. For a small guest that is
milliseconds; for DuckDB's 43 MB it was about six seconds of every run,
nearly all of the run. A database that takes six seconds to answer `SELECT
42` is not one anybody uses, and a container engine starts what it has
already pulled at once.

wasmtime can write the code it compiled to a file and load it again. Doing
that changes one thing nautra has held to: **a blob is checked against its
digest wherever it is used**. The file is native code, and it is run as it
is; there is no digest of it nautra could have known before it was made.

## 1. What is kept, and where

The code a guest compiles to is written to `$NAUTRA_HOME/cache/compiled`,
under the SHA-256 of the bytes it was made from and a hash of the engine
that made it (wasmtime's version and every setting that changes the code).
A run looks there first, under the same name, for the bytes it is about to
run. The bytes themselves are still read from the store and checked against
their digest as before; what is looked up by their digest is only what they
compile to.

`NAUTRA_NO_CACHE=1` keeps nothing and loads nothing.

## 2. Who can put code there

Whoever can write a file nautra loads can make it run their code as the
user. So a file is loaded only when:

- the directory and the file belong to the user nautra runs as, and neither
  is writable by its group or by others (the directory is made `0700`, the
  file `0600`);
- neither is a symbolic link;
- wasmtime accepts it as made by this version of itself for this
  configuration.

Anything else is passed over, compiled again, and the file replaced by one
of the user's own. A file is written whole under another name and renamed
into place, so no reader ever loads half of one.

What this does not defend against is someone who can already write as the
user, in the user's own home. Such a person can change the user's shell,
their `PATH`, or the nautra binary itself; the store's blobs being checked
against their digests never stood in their way. The line this draws is the
same one: the user's account.

## 3. What a person sees

The first run of a guest compiles it, as before. Every run after that loads
it: DuckDB's first query went from about 6.2 s to 0.21 s, SQLite's from
0.13 s to 0.01 s, on an Apple M-series laptop.

The directory is what Docker calls the build cache. `nautra system df`
counts it, `nautra builder prune` empties it, and `nautra system prune`
empties it with the rest. A guest compiled after that is compiled again.

## 4. The invariant, as it now reads

A blob is checked against its digest wherever it is used: pulled, read,
pushed, run. A guest's compiled code is loaded only from what the user
alone can write, and only as wasmtime's own for this engine.

## Not decided yet

- Compiling at `pull` and `build`, so that the first run is as quick as
  the second.
- A ceiling on the directory's size.
