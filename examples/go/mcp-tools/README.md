# mcp-tools

Three tools written in Go, published as one [MCP](https://modelcontextprotocol.io)
server for an agent that runs anywhere. A tool is an ordinary program: it
reads its arguments as JSON on stdin and writes its result on stdout. What
nautra adds is that each tool is started fresh for every call, with the
grants written under its own name in [`nautra.toml`](nautra.toml):

| Tool | Given | So it can |
|---|---|---|
| `csv_rows` | `data/` read-only | read the data, and not change it |
| `add_note` | `notes/` | write there, and nowhere else |
| `sha256` | nothing | only compute |

Whoever calls the tools holds none of this. An agent that is talked into
misusing `csv_rows` still cannot make it write, and one that misuses
`add_note` still cannot make it read the data.

## Build

```bash
bash scripts/build-examples.sh go          # every Go example, to target/wasm/go
```

## A tool by hand

```text
$ echo '{"file": "tides.csv", "where": {"port": "Hakodate"}}' |
    nautra run -i -v ./examples/go/mcp-tools/data:/data:ro target/wasm/go/csv_rows.wasm
[{"date":"2026-12-10","high":"04:12","low":"10:47","port":"Hakodate"},{"date":"2026-12-11","high":"04:58","low":"11:31","port":"Hakodate"}]

$ echo '{"text": "tide"}' | nautra run -i target/wasm/go/sha256.wasm
8a28929ac7f9a17e97a421ac2cd63ac73568ebe87bc0cee641a193d91c761577
```

## The three as a server

The file names a host variable that holds the token a caller must send:

```text
$ export MCP_TOKEN="$(openssl rand -hex 16)"
$ nautra run -f examples/go/mcp-tools/nautra.toml
nautra: tools published at http://127.0.0.1:8000/mcp
```

Any MCP client that speaks HTTP with a bearer token can use it. By hand, a
call is one JSON-RPC request:

```text
$ curl -s http://127.0.0.1:8000/mcp \
    -H "Authorization: Bearer $MCP_TOKEN" -H 'Content-Type: application/json' \
    -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"csv_rows","arguments":{"file":"tides.csv","where":{"port":"Kushiro"}}}}'
{"id":1,"jsonrpc":"2.0","result":{"content":[{"text":"[{\"date\":\"2026-12-10\",\"high\":\"02:51\",\"low\":\"09:14\",\"port\":\"Kushiro\"}]","type":"text"}],"isError":false}}
```

A tool keeps to its own grant. `csv_rows` asked for the notes gets an error
result, because the notes are not among the files it was given:

```text
$ curl -s … -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"csv_rows","arguments":{"file":"../notes/notes.md"}}}'
{"id":2,"jsonrpc":"2.0","result":{"content":[{"text":"open /notes/notes.md: Bad file number","type":"text"}],"isError":true}}
```

Arguments are checked against each tool's `input` schema before the tool is
started, and every call is written to `calls.jsonl`:

```text
{"decision":"allow","exit_code":0,"kind":"tool","name":"csv_rows","time":"2026-12-09T12:52:58Z"}
{"decision":"deny","kind":"tool","name":"sha256","reason":"invalid arguments","time":"2026-12-09T12:44:17Z"}
```

More in [Agents and tools](../../../docs/manuals/agents.md).
