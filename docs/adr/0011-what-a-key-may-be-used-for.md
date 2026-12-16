# ADR-0011: What a key may be used for

Status: proposed, 2026-12-10. Issue: [#61](https://github.com/nautrahq/nautra/issues/61)

A workload uses a secret without holding it. It could still use it for
anything the host accepts. `--only` bounds that.

```text
nautra run --secret KEY@api.example.com --only 'POST api.example.com/v1/messages max=20' agent.wasm
```

## 1. A rule is about a host, not a key

Tied to a secret, the rule would leave `--auth` and a host that knows the
machine by its address outside, and each would need its own words. Tied to
the host it covers every HTTP request there, with a secret, authenticated, or
bare, and it is checked in the one place they all pass (`Outbound::decide`),
before the secret is put on. Wasm and Linux workloads are the same to it.

## 2. It narrows, and has to have something to narrow

A host with a rule gets only what its rules cover. A rule opens nothing. One
whose host no grant names is an error: the likely cause is a host spelled
wrong, and the run would go on without the bound its author believes in.

## 3. A path with two readings is refused

Servers, and what stands before them, do not agree on `..`, `//`, `%2e`,
`%2f`, `;`, `\` or bytes that are not UTF-8. Nautra does not pick a reading:
a request to a host with a rule that has one of them in its path is refused.
So is one with a header or a `_method` query that some frameworks take as
another method or path. Hosts without a rule are as before.

## 4. A count is of the run

`max` is counted for the life of the nautra process and the workload it was
written for, not for an instance: a service starts an instance for each
request and a tool for each call, and a count for each of those bounds
nothing. It is taken when the request is let out, so one that then fails is
counted.

## 5. What it does not do

- The query and the body are not compared. GraphQL is one path.
- There is no rate, and no bound on a body's size.
- A native tool (`command`) has a proxy of its own, Porta's, and does not
  take `only`; a file that gives it one is refused.
- A run that is resumed starts its count again.
