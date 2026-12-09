# sql

SQL over the CSV files of one directory: each `NAME.csv` under `/data` is
the table `NAME`. The engine is [GlueSQL](https://gluesql.org), which is
Rust all the way down, so it builds for WASI with nothing but cargo.

This is the shape a database takes for a Wasm workload: a library inside
the program, and the data as a directory on the run line. There is no
database server, no port and no password. A run that only asks is given the
directory read-only, and then it cannot change the data whatever SQL it is
handed.

## Build

```bash
rustup target add wasm32-wasip2            # once
bash scripts/build-examples.sh rust        # every Rust example, to target/wasm/rust
```

or this one alone:

```bash
cd examples/rust/sql
cargo build --release --target wasm32-wasip2     # target/wasm32-wasip2/release/sql.wasm
```

## Run

[`data/tides.csv`](data/tides.csv) is the table `tides`:

```text
$ nautra run -v ./examples/rust/sql/data:/data:ro target/wasm/rust/sql.wasm \
    'SELECT port, COUNT(*) AS days, MIN(high) AS earliest FROM tides GROUP BY port ORDER BY port'
port      days  earliest
Hakodate  2     04:12
Kushiro   1     02:51
Otaru     2     03:36

$ nautra run -v ./examples/rust/sql/data:/data:ro target/wasm/rust/sql.wasm \
    "SELECT * FROM tides WHERE port = 'Otaru'"
port   date        high   low
Otaru  2026-12-10  03:36  09:58
Otaru  2026-12-11  04:20  10:44
```

Each argument is one or more statements. With no arguments they are read
from stdin, which a run reads only with `-i`:

```text
$ cp -r examples/rust/sql/data my-data
$ cat changes.sql
CREATE TABLE notes (id INTEGER, text TEXT);
INSERT INTO notes VALUES (1, 'high water at 04:12'), (2, NULL);
SELECT * FROM notes;

$ nautra run -i -v ./my-data:/data target/wasm/rust/sql.wasm < changes.sql
created
inserted 2
id  text
1   high water at 04:12
2
```

A new table is a new CSV file, with its columns' types beside it in
`notes.sql`. A CSV file with no such file beside it is read with every
column as text.

## What the run line decides

The same program, given the same directory read-only, answers questions and
cannot change anything:

```text
$ nautra run -v ./my-data:/data:ro target/wasm/rust/sql.wasm \
    "INSERT INTO tides VALUES ('Nemuro', '2026-12-10', '02:10', '08:40')"
sql: storage: Operation not permitted (os error 63)
```

## Size and start

The binary is 4 MB, and nautra compiles a binary each time it starts a run:
on an Apple silicon laptop a query takes about 0.3 s, nearly all of it that
compilation. A service pays it once, when it starts. The release profile in
[`Cargo.toml`](Cargo.toml) is set for size; with cargo's own it is 11.7 MB
and 0.55 s.

## SQLite and DuckDB

Both run here too. They are C and C++, and build for WASI with
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk): see
[sqlite](../sqlite/) and [duckdb](../duckdb/).

## As an image

```bash
nautra build -t sql examples/rust/sql
nautra run -v ./examples/rust/sql/data:/data:ro sql 'SELECT COUNT(*) AS n FROM tides'
```
