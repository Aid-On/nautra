# Secrets

A workload that calls an API needs a key, and a workload that holds a key
can send it anywhere it can reach. Nautra separates the two: the workload
uses the key and never holds it.

## A key on requests to one host

```text
$ export API_TOKEN=…
$ nautra run --secret API_TOKEN@api.example.com app.wasm
```

`--secret NAME@HOST` takes the host variable `NAME` and binds it to `HOST`.

- Inside the workload, `NAME` is a **placeholder** such as
  `nautra-secret-3f9a…`: a value that means nothing.
- The workload sends the placeholder in whatever header its HTTP client
  uses. On a request to `HOST`, nautra puts the real value in its place.
  In `Authorization: Basic` it is found inside the encoded user and password,
  so `curl -u user:$NAME` and `git` over HTTPS work as they are.
- A request that carries the placeholder to any other host is refused.
- The grant also opens HTTPS to `HOST`, on port 443 unless a port is
  written, and nothing more.

The real value exists in nautra's own process and nowhere the workload can
read. It is not in the workload's memory or environment, and no log, audit
record or run file holds it.

A secret may be bound to several hosts, and a run may have several secrets:

```bash
nautra run \
  --secret MODEL_KEY@api.example.com \
  --secret STORE_KEY@objects.example.com:8443,backup.example.com \
  app.wasm
```

A host a secret is bound to is trusted with it: binding a key to a host you
do not control gives that host the key.

Where the host leads is held to what any granted name is held to. A name
that resolves to this machine or to a private network is refused, whoever
answered for it; an address in those ranges is reached only when the grant
writes the address itself (`--secret KEY@127.0.0.1:8080`). See
[Networking](networking.md).

## What a key may be used for

A workload that cannot read a key can still use it for anything the host
accepts: delete what the key may delete, spend what it may spend. `--only`
says which requests to a host go out:

```bash
nautra run \
  --secret MODEL_KEY@api.example.com \
  --only 'POST api.example.com/v1/messages max=20' \
  agent.wasm
```

A host with an `--only` gets no other HTTP request, whether it carries a key
or not. The option may be given more than once; a request that any of them
covers goes out. It opens nothing: the host is named by a `--secret`,
`--auth` or `--allow-net` beside it, and a run where none does is refused
before it starts.

- **Method**: `POST`, `GET,HEAD`, or `*` for any.
- **Path**: compared exactly, letter by letter. One that ends in `/*` is
  everything under it, so `/v1/files/*` covers `/v1/files/a/b` and not
  `/v1/files`.
- **`max=N`**: how many requests the rule lets out in the whole run. A tool
  called many times, and a service with many requests, spend from one count.
  A request that then fails has been counted.

A path that a server may read as another is refused: one with `..`, `//`,
`;`, or a character encoded that is written as itself, such as `%2e`. So are
the headers and the `_method` query by which some servers take another method
or path.

What it cannot see: the query and the body are not compared. An API with one
address for every operation, such as GraphQL, is not narrowed by a path, and
a server that reads `_method` in a form is not covered. With `--allow-net`,
raw sockets to the host are held to the address and port only; a key is never
on them.

## Why not `-e`

`-e API_TOKEN` puts the real value in the workload's environment. The
workload, and any code it was built with, can then send it to every
destination the run grants, and print it. Use `-e` for settings and
`--secret` for anything that would matter if it leaked.

## Requests signed as the host

Some services take no key on the request. They want each request signed
with one, or a token made from one. `--auth` names the destination and the
scheme, and nautra authenticates every request to it on the way out, as the
host:

```text
$ export AWS_ACCESS_KEY_ID=… AWS_SECRET_ACCESS_KEY=…
$ nautra run --auth sigv4@bedrock-runtime.us-east-1.amazonaws.com agent.wasm
```

The workload sends the request it would send to an open endpoint and holds
nothing at all, not even a placeholder. An `Authorization` header of its own
is replaced. The same workload runs against another provider by changing
this line, not the program.

`sigv4` is the one scheme so far: AWS Signature Version 4, which
S3-compatible stores ask for too. The region and the service are read off an
AWS host name. For any other host they are written out, and `env` names the
prefix of the host variables that hold the keys (`AWS` unless said):

```bash
nautra run --auth sigv4@objects.example.com,region=auto,service=s3,env=STORE app.wasm
```

A request to a destination granted with `--auth` is never sent
unauthenticated: if the host lacks what the scheme needs, the run is refused
before it starts. A signature covers the whole body, so a request over
32 MiB is refused.

## In a file

In a [`nautra.toml`](../reference/nautra-toml.md), the same grants are
`secrets` and `auth`, and each tool has its own:

```toml
[agent]
image = "ghcr.io/you/agent:v1"
secrets = ["MODEL_KEY@api.example.com"]
only = ["POST api.example.com/v1/messages max=20"]

[tools.search]
image = "ghcr.io/you/mcp-call:v1"
secrets = ["MCP_TOKEN@mcp.example.com"]     # the agent never sees this one
```

## What is recorded

With `--audit`, each HTTP request's line names the secrets it carried and
the scheme it was authenticated with, by name. It never holds a value. With
`--record`, request headers are not written down, so a record never holds a
secret either.

## Registry logins are something else

A login to a registry is nautra's own, for pulling and pushing images, and
is never given to a workload. See [Registries](registries.md#logins).

## See also

- [ADR-0004](../adr/0004-signed-requests.md): what a scheme is
- [Networking](networking.md)
