# Agents and tools

An agent here is an ordinary component whose every dealing with the world is
an HTTP request, and nautra decides what each URL means. A model is a
granted host with a bound secret. Tools are one
[MCP](https://modelcontextprotocol.io) server at `http://tools.nautra/`, a
name that never leaves nautra, and each tool behind it is another image,
started fresh for every call with grants of its own.

## A workload and its tools

Which tools a workload has is written in a file:

```toml
# nautra.toml
[agent]
image = "ghcr.io/you/agent:v1"
env = ["MODEL_URL=https://api.example.com/v1/chat/completions"]
secrets = ["MODEL_KEY@api.example.com"]     # the agent holds a placeholder
timeout = "2m"
max_tool_calls = 16

[tools.read_file]
image = "ghcr.io/you/fs-tools@sha256:…"     # pinned by naming its digest
description = "Read a file from the workspace."
input = { type = "object", properties = { path = { type = "string" } }, required = ["path"] }
mounts = ["./workspace:/work:ro"]           # this tool's, not the agent's

[tools.upper]
image = "upper:v1"                           # no grants: it can only compute
```

```text
$ nautra run -f nautra.toml "What does the note say?"
The note says: THE TIDE IS IN
```

The file says nothing a `run` line could not. Each entry's `mounts`, `net`,
`env`, `secrets`, `auth`, `timeout`, `memory` and `fuel` are the options of
the same names, read by the same parser. Paths in the file are relative to
the file. Options on the command line add to the `[agent]` entry.

What this gives:

- **The agent does not hold what its tools hold.** The tool that reads the
  workspace has the mount; the agent does not. The tool that calls a remote
  API has that key; the agent does not.
- **A tool cannot keep anything.** It is a fresh instance for every call,
  and ends when it has answered.
- **Every call is counted and can be recorded.** `max_calls` on a tool and
  `max_tool_calls` on the agent are ceilings; past them a call returns an
  error result and nothing runs. With `--audit`, every tool call is recorded
  beside the network decisions, the tools' own included.

## A tool is a command

A tool is any command image. It gets the call's arguments as JSON on stdin,
and its stdout is the result, so it can be tried by hand:

```text
$ echo '{"text": "tide"}' | nautra run -i upper:v1
TIDE
```

Arguments are checked against `input` (a JSON Schema) on the host before the
tool is started, and a refusal says what was wrong, so a model can correct
the call.

[`examples/agent`](../../examples/agent) is a complete agent in about a
hundred lines, with two tools.

## Checks

A check is an image the operator requires to agree. It is run fresh, under
its own grants, and is told what it is being asked about as JSON on stdin.
Exit 0 is agreement; anything else is a refusal whose output is the reason.

```toml
[checks.only_notes]
image = "checks/only-notes:v1"
before = ["write_file"]                  # consulted before these tools; "*" is every tool

[checks.has_summary]
image = "checks/has-summary:v1"
finish = true                            # must accept the work before the run is accepted
mounts = ["./workspace:/work:ro"]        # it looks for itself, not through the agent
```

A check set `before` a tool sees the tool's name and arguments. If it
refuses, the tool is not run and the caller gets the reason as an error
result.

A `finish` check runs when the workload ends with exit code 0. If it
refuses, the run ends with exit code 4 and the reason: a workload saying it
is done is a claim, and the check is what accepts it. So that an agent can
find out while it can still act, the same checks are offered to it as a
tool, `verify`, which returns what they object to.

## Agents as tools

A tool can be another agent: a whole composition file, with a model and
tools of its own. It takes one argument, `task`.

```toml
[tools.reviewer]
agent = "reviewer.toml"
description = "Review a proposed change independently."
```

The agent behind it gets nothing of the caller's: not its conversation, its
secrets, its mounts or its tools. Handing work on is limited to four deep.

## Remote MCP servers

A remote MCP server is given to an agent as a tool image that calls it
([`examples/tools/mcp_call.almd`](../../examples/tools/mcp_call.almd) is
one, in sixty lines), so the server is a granted host and a bound secret
like any other, and nautra itself knows nothing about it.

```toml
[tools.search]
image = "ghcr.io/you/mcp-call:v1"
description = "Search the knowledge base."
env = ["MCP_URL=https://mcp.example.com/mcp", "MCP_TOOL=search"]
secrets = ["MCP_TOKEN@mcp.example.com"]
```

## Publishing an agent

An agent is a workload that ends. A platform that hosts agents wants a
server. `[invoke]` beside `[agent]` publishes the agent without changing it:
each POST is one whole run.

```toml
[invoke]
listen = "8080"            # PORT (this machine) or ADDRESS:PORT
token = "DOOR_TOKEN"       # or open = true, behind a platform that authenticates
```

See [Services](services.md#a-workload-run-once-per-request). This is the
shape Amazon Bedrock AgentCore Runtime asks of a container;
[`examples/platforms`](../../examples/platforms/) has what goes in one.

## Publishing tools to an agent that runs elsewhere

An agent does not have to be Wasm, or run under nautra, to use these tools.
A file with `[mcp]` in place of `[agent]` publishes its tools as an MCP
server:

```toml
[mcp]
listen = "8000"            # PORT (this machine) or ADDRESS:PORT
token = "MCP_TOKEN"        # the host variable holding the callers' bearer token
audit = "calls.jsonl"

[tools.read_file]
image = "ghcr.io/you/read-file:v1"
mounts = ["./ws:/work:ro"]
```

```text
$ MCP_TOKEN=… nautra run -f tools.toml
nautra: tools published at http://127.0.0.1:8000/mcp
```

Each call is what it is inside a run: arguments checked against the schema,
`before` checks first, a fresh instance under the tool's own grants, the
call recorded. Requests are JSON-RPC over `POST /mcp`.

Whoever reaches the address can call the tools, so beyond this machine the
file must say who may: a `token`, or `open = true` where a platform in
front of nautra authenticates.

A file that says neither listens on this machine, for callers on this
machine. A web page is not one of them: a request a browser sends from a
page of another site, or to a name of somebody else's that was pointed at
this machine, is answered 403 and no tool is run.

## Native commands

Nautra confines Wasm. When an agent needs a native program (git, a
compiler, a test runner), a tool or a check names it with `command` in place
of `image`, and nautra confines it with the host kernel, through the sandbox
of its sister project [Porta](https://github.com/almide/porta), which is
built into nautra. Nothing else has to be installed.

```toml
[tools.git_log]
command = ["git", "log", "--oneline", "-5"]
description = "The last five commits."
mounts = ["./repo:ro"]

[checks.tests_pass]
command = ["cargo", "test", "--offline"]
finish = true
mounts = ["./repo"]
reads = "open"                           # a toolchain reads outside its mounts
```

The grants are nautra's words, turned into one sandbox request, with
nautra's stance kept: no network unless named, and reads confined to the
mounts and the system directories unless `reads = "open"`. Four things
differ from a Wasm entry, because a native process is a different thing to
confine:

- a mount is a host directory seen where it is (`DIR` or `DIR:ro`), with no
  guest path; the command starts in its first mount;
- every native command may write under `/tmp`, its scratch space, which is
  the host's own `/tmp`: a read-only mount there is refused, since it could
  not be kept, and nothing a command must not change belongs there;
- network is granted by host name (over HTTPS) or by port, not by address
  and not by both. An entry the sandbox could not hold to its words is
  refused, not run more openly. The sandbox holds a port on every address,
  so a port is granted as every address written out, both families
  together: `net = ["0.0.0.0/0:8080", "::/0:8080"]`. `*` and `public` are
  the public internet, which the sandbox cannot tell apart from the rest,
  so they are refused here;
- `memory` and `fuel` do not apply; `porta = ["--max-procs", "200"]` sets
  what only the sandbox has a word for.

The arguments still arrive as JSON on stdin and the result is stdout. On
Linux the sandbox is Landlock, seccomp and namespaces; on macOS,
`sandbox-exec`.

## See also

- The [nautra.toml reference](../reference/nautra-toml.md): every table and key
- [Record, replay, resume](record-replay.md)
- [ADR-0002](../adr/0002-agents.md), [ADR-0003](../adr/0003-platforms.md)
