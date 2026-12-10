# Examples

Programs to run under nautra, in Go and Rust, each with the run line that
gives it what it needs and what happens when the line gives less. They are
in the repository under
[`examples/`](https://github.com/Aid-On/nautra/tree/main/examples), and the
integration suite runs every one of them on each change.

| Example | Language | Shows |
|---|---|---|
| [reach](../../examples/rust/reach/README.md) | Rust | what a run can reach, one grant at a time, and the record of what was refused |
| [wordfreq](../../examples/go/wordfreq/README.md) | Go | a filter: stdin with `-i`, and nothing else |
| [thumbnail](../../examples/go/thumbnail/README.md) | Go | a file converter that sees one directory to read and one to write |
| [kv](../../examples/rust/kv/README.md) | Rust | an embedded database in one mounted directory, read-only for a run that only reads |
| [sql](../../examples/rust/sql/README.md) | Rust | SQL over the CSV files of one directory |
| [notes-api](../../examples/rust/notes-api/README.md) | Rust | an HTTP service with `-p` that keeps its state in one directory |
| [kv-server](../../examples/rust/kv-server/README.md) | Rust | a server that listens itself on a port published with `-p`, and speaks the Redis protocol |
| [mcp-tools](../../examples/go/mcp-tools/README.md) | Go | three tools published as an MCP server, each with grants of its own |
| [agent](../../examples/agent/nautra.toml) | Almide | an agent whose model key it never holds, with two tools |
| [platforms](../../examples/platforms/README.md) | Dockerfile | what goes in a container for a platform that hosts agents |

## Try one

`reach` says what it can reach. With nothing granted, nothing is there:

```text
$ nautra run target/wasm/rust/reach.wasm
environment          empty
/                    refused (No such file or directory (os error 44))
/etc/passwd          refused (No such file or directory (os error 44))
example.com:80       refused (Permission denied (os error 2))
```

Each grant turns one line around, and only that one:

```text
$ nautra run -e GREETING=hello -v ./examples/rust/sql/data:/data:ro --allow-net example.com:80 \
    target/wasm/rust/reach.wasm /data /etc/passwd example.com:80 example.org:80
environment          GREETING
/data                a directory, read-only: tides.csv
/etc/passwd          refused (No such file or directory (os error 44))
example.com:80       connected to [2606:4700:10::ac42:93f3]:80: HTTP/1.1 200 OK
example.org:80       refused (Permission denied (os error 2))
```

## Building them

From a checkout of the repository:

```bash
bash scripts/build-examples.sh go rust     # to target/wasm/go and target/wasm/rust
```

| Language | Needs | Builds |
|---|---|---|
| Go | Go 1.21 or newer | WASI preview 1 modules |
| Rust | cargo, and `rustup target add wasm32-wasip2` | WASI 0.2 components |

Each example also builds on its own with the one command its README gives.

## A database without a server

A database server as it ships is a Linux program, and is not something to
run here. A database that is a library is: it is part of the program, and
its data is a directory on the run line.

- [kv](../../examples/rust/kv/README.md) uses
  [redb](https://www.redb.org), a transactional key-value store.
- [sql](../../examples/rust/sql/README.md) uses
  [GlueSQL](https://gluesql.org) over CSV files.

Both are Rust all the way down and build with cargo alone. A run that only
reads is given the directory read-only, and then it cannot change the data
whatever it is asked to do:

```text
$ nautra run -v ./data:/data:ro sql.wasm "INSERT INTO tides VALUES ('Nemuro', '2026-12-10', '02:10', '08:40')"
sql: storage: Operation not permitted (os error 63)
```

SQLite and DuckDB are C and C++ and build for WASI with
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk). There is no example of
either yet.

## See also

- [Building a workload](workloads.md): what to build, and what a program can
  expect once it runs
- [Grants](../manuals/grants.md): everything a run line can give
