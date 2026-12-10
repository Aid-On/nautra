# duckdb

SQL in [DuckDB](https://duckdb.org): over the files of a directory, and in a
database file or in memory. DuckDB itself is inside the program, the C++
source the `duckdb` crate carries, compiled for WASI.

Where a container would run a database server and a client would connect to
it, this is one program and a directory. It is given the files to read and
the place to write, and nothing else: no port, no user, no network.

DuckDB's own WebAssembly build, DuckDB-Wasm, is made with Emscripten for a
browser's JavaScript, and does not run here. This is the same source built
for WASI, which takes a C++ compiler for WASI and the few files in
[`wasi/`](wasi).

## Build

DuckDB is C++, so this example needs
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk/releases) besides cargo.
The script fetches the release this was built with, checks it and unpacks it
under `.tools/`; or unpack one yourself and name it.

```bash
export WASI_SDK_PATH="$(bash scripts/install-wasi-sdk.sh)"   # once: about 190 MB
rustup target add wasm32-wasip2                              # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone, from its directory (cargo reads
[`.cargo/config.toml`](.cargo/config.toml) only there):

```bash
cd examples/rust/duckdb
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/duckdb.wasm
```

The first build compiles all of DuckDB: about 17 minutes of CPU time, two
minutes on the 14-core laptop this was written on. Without `WASI_SDK_PATH`
the build script leaves this example out and says so.

## Run

The first argument is the database: a file, or `:memory:` for none. Each
argument after it is one statement. With none, statements are read from
stdin, which a run reads only with `-i`.

A CSV file is a table as it stands, its columns' types found by reading it:

```text
$ nautra run -v ./examples/rust/sql/data:/data:ro target/wasm/rust/duckdb.wasm :memory: \
    "SELECT port, COUNT(*) AS days, MIN(high) AS earliest FROM '/data/tides.csv' GROUP BY port ORDER BY port"
port      days  earliest
Hakodate  2     04:12:00
Kushiro   1     02:51:00
Otaru     2     03:36:00

$ nautra run -v ./examples/rust/sql/data:/data:ro target/wasm/rust/duckdb.wasm :memory: \
    "DESCRIBE FROM '/data/tides.csv'"
column_name  column_type  null  key  default  extra
port         VARCHAR      YES
date         DATE         YES
high         TIME         YES
low          TIME         YES
```

A database file is made in a directory the run may write. Here the CSV is
given read-only at `/in` and the database's directory at `/data`:

```text
$ mkdir my-data
$ nautra run -v ./examples/rust/sql/data:/in:ro -v ./my-data:/data target/wasm/rust/duckdb.wasm \
    /data/tides.duckdb "CREATE TABLE tides AS FROM '/in/tides.csv'"
Count
5

$ nautra run -v ./my-data:/data:ro target/wasm/rust/duckdb.wasm /data/tides.duckdb \
    "SELECT date, port, high, RANK() OVER (PARTITION BY date ORDER BY high) AS turn FROM tides ORDER BY date, turn"
date        port      high      turn
2026-12-10  Kushiro   02:51:00  1
2026-12-10  Otaru     03:36:00  2
2026-12-10  Hakodate  04:12:00  3
2026-12-11  Otaru     04:20:00  1
2026-12-11  Hakodate  04:58:00  2
```

and an answer leaves as a file:

```text
$ nautra run -v ./my-data:/data target/wasm/rust/duckdb.wasm /data/tides.duckdb \
    "COPY (SELECT port, COUNT(*) AS days FROM tides GROUP BY ALL ORDER BY ALL) TO '/data/days.csv' (HEADER)"
Count
3

$ cat my-data/days.csv
port,days
Hakodate,2
Kushiro,1
Otaru,2
```

Parquet and JSON are read and written the same way, with no database at
all. This turns the CSV file into a Parquet file and asks the Parquet file a
question:

```text
$ nautra run -v ./examples/rust/sql/data:/in:ro -v ./my-data:/data target/wasm/rust/duckdb.wasm :memory: \
    "COPY (FROM '/in/tides.csv') TO '/data/tides.parquet'" \
    "SELECT port, COUNT(*) AS days FROM '/data/tides.parquet' GROUP BY ALL ORDER BY ALL"
Count
5
port      days
Hakodate  2
Kushiro   1
Otaru     2
```

## What the run line decides

Given the directory read-only, the program answers questions and cannot
change the database, whatever SQL it is handed:

```text
$ nautra run -v ./my-data:/data:ro target/wasm/rust/duckdb.wasm /data/tides.duckdb 'DELETE FROM tides'
duckdb: Invalid Input Error: Cannot execute statement of type "EXECUTE" on database "tides" which is attached in read-only mode!
```

Given no directory, there is no file to find:

```text
$ nautra run target/wasm/rust/duckdb.wasm :memory: "SELECT * FROM '/data/tides.csv'"
duckdb: IO Error: No files found that match the pattern "/data/tides.csv"
```

DuckDB can fetch extensions and read files over HTTP. This build has neither
the HTTP extension nor a way to load one, and the run has no network it was
not granted: a URL is refused by DuckDB before nautra is asked.

## What WASI changes

- **No file locks.** WASI has none, and DuckDB asks for one on every file it
  writes and on a database it opens. Left alone it stops there: *Could not
  set lock on file*, for a database and for a `COPY` alike. Here its request
  is answered *held* by a function the linker puts in `fcntl`'s place
  ([`wasi/missing.c`](wasi/missing.c)), and nothing holds it.
- **So the program locks the database itself.** Before it opens a database
  file to write, it makes the directory `tides.duckdb.lock` beside it, and
  removes it when it is done (`open` in [`src/main.rs`](src/main.rs)). Runs
  of this program take turns: one waits up to five seconds, then says
  *database is locked*. A run stopped in the middle leaves the directory
  behind, and it is yours to remove. A run given the directory read-only
  takes no lock: do not let another write the file while it reads. Files
  written by `COPY` are not locked at all.
- **One thread.** `DUCKDB_NO_THREADS`: WASI 0.2 has no others.
- **Exceptions.** DuckDB throws them. They are compiled in the encoding
  wasmtime runs, which is not clang's default
  (`-fwasm-exceptions -mllvm -wasm-use-legacy-eh=false`).
- **Extensions.** Only what is linked in: Parquet and JSON here (the
  crate's `parquet` and `json` features), and no HTTP. The program is linked
  whole and loads no code once it runs, so `INSTALL` and `LOAD` have nothing
  to work with.
- **What POSIX has and WASI has not.** [`wasi/wasi_shim.h`](wasi/wasi_shim.h)
  and two stand-in headers answer for the limit on open files, the
  terminal's width, other processes, CPU numbers, network interfaces and
  Unix sockets. Each answer is that there is none.

## Size and start

The binary is 43 MB. On an Apple silicon laptop with 14 cores the first
query takes about 6 s and 50 s of CPU time, nearly all of it compiling the
binary. Nautra keeps what it compiled
([ADR-0009](../../../docs/adr/0009-compiled-code-kept.md)), and every query
after that takes about 0.2 s. The kept code is 162 MB; `nautra system df`
shows it as the build cache and `nautra builder prune` removes it.

## As an image

```bash
nautra build -t duckdb examples/rust/duckdb
nautra run -v ./examples/rust/sql/data:/data:ro duckdb :memory: "SELECT COUNT(*) AS n FROM '/data/tides.csv'"
```
