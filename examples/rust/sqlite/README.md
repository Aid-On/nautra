# sqlite

SQL against one [SQLite](https://sqlite.org) database file. SQLite itself is
inside the program: the C source the `rusqlite` crate carries, compiled for
WASI.

This is what a database is for a Wasm workload: a library in the program and
a file in a directory on the run line. Nothing listens, and there is no
user or password to keep. The file is an ordinary SQLite database: `sqlite3`
on the host opens the one this program wrote, and this program opens one
made anywhere else.

## Build

SQLite is C, so this example needs a C compiler for WASI besides cargo:
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk/releases). The script
fetches the release this was built with, checks it and unpacks it under
`.tools/`; or unpack one yourself and name it.

```bash
export WASI_SDK_PATH="$(bash scripts/install-wasi-sdk.sh)"   # once: about 190 MB
rustup target add wasm32-wasip2                              # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone:

```bash
cd examples/rust/sqlite
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/sqlite.wasm
```

Without `WASI_SDK_PATH` the build script leaves this example out and says
so, and cargo alone stops at *'stdio.h' file not found*.

## Run

The first argument is the database file; each one after it is one or more
statements. With none they are read from stdin, which a run reads only with
`-i`. [`tides.sql`](tides.sql) makes a table and fills it:

```text
$ mkdir my-data
$ nautra run -i -v ./my-data:/data target/wasm/rust/sqlite.wasm /data/tides.db < examples/rust/sqlite/tides.sql
changed 5

$ nautra run -v ./my-data:/data:ro target/wasm/rust/sqlite.wasm /data/tides.db \
    'SELECT port, COUNT(*) AS days, MIN(high) AS earliest FROM tides GROUP BY port ORDER BY port'
port      days  earliest
Hakodate  2     04:12
Kushiro   1     02:51
Otaru     2     03:36
```

Several statements are one transaction when they say so. One that fails
leaves the file as it was:

```text
$ nautra run -v ./my-data:/data target/wasm/rust/sqlite.wasm /data/tides.db \
    "BEGIN; UPDATE tides SET high = '04:15' WHERE port = 'Hakodate' AND date = '2026-12-10'; INSERT INTO tides VALUES ('Nemuro', '2026-12-10', '02:10', '08:40'); COMMIT" \
    "SELECT port, high FROM tides WHERE date = '2026-12-10' ORDER BY high"
changed 1
changed 1
port      high
Nemuro    02:10
Kushiro   02:51
Otaru     03:36
Hakodate  04:15

$ nautra run -v ./my-data:/data target/wasm/rust/sqlite.wasm /data/tides.db \
    "BEGIN; DELETE FROM tides; INSERT INTO tides VALUES ('Otaru', NULL, NULL, NULL); COMMIT"
changed 6
sqlite: NOT NULL constraint failed: tides.date

$ nautra run -v ./my-data:/data:ro target/wasm/rust/sqlite.wasm /data/tides.db 'SELECT COUNT(*) AS n FROM tides'
n
6
```

The host reads the same file:

```text
$ sqlite3 my-data/tides.db "SELECT port, high FROM tides WHERE port = 'Nemuro'"
Nemuro|02:10
```

## What the run line decides

Given the directory read-only, the program answers questions and cannot
change the file, whatever SQL it is handed:

```text
$ nautra run -v ./my-data:/data:ro target/wasm/rust/sqlite.wasm /data/tides.db 'DELETE FROM tides'
sqlite: attempt to write a readonly database
```

and given no directory, there is no file to open:

```text
$ nautra run target/wasm/rust/sqlite.wasm /data/tides.db 'SELECT 1'
sqlite: /data/tides.db: unable to open database file: /data/tides.db: is its directory on the run line? -v DIR:/data, or -v DIR:/data:ro to only read
```

## Two runs, one file

Runs that use the same file at the same moment take turns, and the file
stays whole. This program waits up to five seconds for its turn, then says
*database is locked*.

## What WASI changes

- **The lock is a directory.** Built for WASI, SQLite locks a database by
  making the directory `tides.db.lock` beside it, for reading as well as
  writing. Every run sees it. `sqlite3` on the host locks another way and
  does not: do not write from the host while a run does. A run stopped in
  the middle of a statement can leave the directory behind, and then every
  run says *database is locked* until you remove it.
- **A read-only directory needs `immutable`.** On a read-only mount that
  directory cannot be made, and SQLite refuses the first query (*access
  permission denied*). Opened as `file:…?immutable=1` it takes no lock and
  reads: see `open` in [`src/main.rs`](src/main.rs). `immutable` is a
  promise that nothing changes the file meanwhile: do not let another run
  write it while a read-only one reads.
- **One thread, and no write-ahead log.** The crate builds SQLite with
  `SQLITE_THREADSAFE=0` for WASI, and SQLite leaves WAL out there.

## Size and start

The binary is 1.2 MB. On an Apple silicon laptop a query takes about 0.18 s,
and about 0.12 s of that passes before the program's first line: nautra
compiles a binary each time it starts a run. A service pays that once, when
it starts.

## As an image

```bash
nautra build -t sqlite examples/rust/sqlite
nautra run -v ./my-data:/data:ro sqlite /data/tides.db 'SELECT COUNT(*) AS n FROM tides'
```
