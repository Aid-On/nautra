# Networking

A workload has no network. `--allow-net` names a destination it may reach,
and a run may have as many as it needs. A grant covers sockets and outbound
HTTP (`wasi:http`) alike.

```text
$ nautra run dial.wasm 127.0.0.1 8080
Error: tcp_connect(127.0.0.1:8080): permission denied

$ nautra run --allow-net 127.0.0.1:8080 dial.wasm 127.0.0.1 8080
connected to 127.0.0.1:8080
```

There are no networks to create, no bridges, and no names that resolve
between runs. A workload reaches another one the way it reaches anything:
through a destination that was granted.

Listening is apart from all of this, and no `--allow-net` opens it. An HTTP
service is a component that exports a handler, and nautra listens for it.
A workload that holds a socket itself binds the port it is given. Either
way the port is published with `-p`: see [Services](services.md).

## What a grant can name

| Grant | Reaches |
|---|---|
| `--allow-net api.example.com:443` | that host, on that port |
| `--allow-net api.example.com` | that host, on any port |
| `--allow-net 127.0.0.1:8080` | that address, on that port |
| `--allow-net [::1]:8080` | an IPv6 address is written in brackets when a port follows |
| `--allow-net 10.0.0.0/8:5432` | a range of addresses, on that port |
| `--allow-net '*:443'` | any address on the public internet, on that port |
| `--allow-net '*'` | any address on the public internet, on any port |
| `--allow-net public:443` | the same as `*:443` |
| `--allow-net 0.0.0.0/0:8080`, `--allow-net ::/0:8080` | every address there is, on that port |

## A name never leads inward

A host granted by name is looked up, and every address it resolves to is
checked. An address on this machine, on a private or link-local network, or
in any other reserved range is left out: the workload is not told of it, and
nothing connects to it. The ranges are:

| | |
|---|---|
| this machine | `127.0.0.0/8`, `::1` |
| private networks | `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fc00::/7` |
| link-local networks and cloud metadata | `169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254` |
| unspecified | `0.0.0.0`, `::` |
| every other reserved range | documentation, multicast, carrier-grade NAT and the rest |

An IPv4 address written as IPv6 (`::ffff:127.0.0.1`) is judged as the IPv4
address it is.

Sockets and HTTP then connect to an address that was checked, never to the
name again. A name whose answer changes between two lookups (DNS rebinding)
reaches nothing that was not checked.

`*` and `public` follow the same rule: they are the public internet, which
is every address but those ranges.

```text
$ nautra run --allow-net '*' dial.wasm 127.0.0.1 8080
nautra: 127.0.0.1:8080 is in 127.0.0.0/8, not on the public internet, and * and public reach only the public internet: to reach it, grant the address itself, --allow-net 127.0.0.1:8080, or a range that holds it
Error: tcp_connect(127.0.0.1:8080): permission denied
```

## Reaching this machine or a private network

Grant the address as itself, or a range that holds it. A grant that writes
an address out is taken at its word:

```bash
nautra run --allow-net 127.0.0.1:8080 app.wasm                              # this machine, port 8080
nautra run --allow-net 10.0.0.0/8:5432 app.wasm                             # a private network, port 5432
nautra run --allow-net db.internal:5432 --allow-net 10.0.0.7:5432 app.wasm  # a name, and the address it leads to
```

The last line is how a name inside a private network is reached: the name
is granted so that it may be looked up, and the address so that it may be
connected to.

## Lookups

A name is looked up only if it was granted, because a lookup is itself a
message to the outside. A grant that reaches hosts it does not name (`*`,
`public`, `0.0.0.0/0`, `::/0`) lets any name be looked up.

## HTTP

For outbound HTTP the host in the URL is matched against the grants, and a
request to anywhere else is refused before a connection is made. The
workload's HTTP client sees the refusal as a failed request:

```text
$ nautra run fetch.wasm https://example.com/
Error: http request to "https://example.com/" failed (HTTP-request-denied)

$ nautra run --allow-net example.com:443 fetch.wasm https://example.com/
200 577 characters
```

A port in a grant is the port of the connection: `https://` is 443 and
`http://` is 80 unless the URL says otherwise.

## The audit record

`--audit FILE` appends one line of JSON for every decision at the run's
network boundary: each socket connection, each name lookup, each HTTP
request with its destination, path and status, and each refusal with its
reason.

```text
$ nautra run --audit run.jsonl --allow-net 127.0.0.1:8080 fetch.wasm http://127.0.0.1:8080/index.html
200 20 characters

$ cat run.jsonl
{"address":"127.0.0.1","addresses":["127.0.0.1"],"decision":"allow","host":"127.0.0.1","kind":"http","method":"GET","path":"/index.html","port":8080,"scheme":"http","secrets":[],"status":200,"time":"2026-12-09T09:40:03Z"}
```

It never holds a header value, a query string or a secret. A refusal is
recorded even when the run has no network grant at all. The fields are in
the [audit record reference](../reference/audit-record.md).

## See also

- [Secrets](secrets.md): keys on requests, and requests signed as the host
- [Security model](security.md)
