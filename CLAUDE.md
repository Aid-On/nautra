# Nautra

A container engine for WebAssembly: build, ship and run `.wasm` workloads with
exactly the grants the `run` line names. Almide 0.71 (0.71.0-rc1, dialect
epoch 18) for everything that decides, and for a run that ends, which
Almide's `wasmhost` module runs; Rust (wasmtime) for a run that serves, until
ADR-0006 stage 4.
Design decisions: [docs/adr/](docs/adr/) — read them before proposing a
change in direction.
ADR-0001 is the foundation; ADR-0002 is how agents run here and the order
that work is done in; ADR-0003 is hosted agent platforms and publishing
tools over MCP; ADR-0004 is requests the host authenticates (`--auth`) and
what a scheme is; ADR-0005 is the permissions an Almide artifact declares,
and how a run is compared with them; ADR-0006 is where `native/` goes: into
Almide, stage by stage, until Nautra's own code is Almide alone.

## Layout

| | |
|---|---|
| `src/main.almd`, `help.almd` | command dispatch, one function per command |
| `src/grants.almd` | the `run` options: what a workload is given |
| `src/reference.almd` | image names `[registry/]name[:tag][@digest]` |
| `src/oci.almd` | OCI wire types, with their wire names |
| `src/store.almd` | the local store, an OCI image layout |
| `src/image.almd` | Nautrafile, building an image, what an image asks for |
| `src/registry.almd` | OCI Distribution: pull, push, authentication |
| `src/compose.almd` | `nautra.toml`: a workload and its tools, read into `run` options; or, with `[mcp]`, tools published with no workload; `[invoke]`, a workload run once per request, as CGI with `cgi = true` |
| `src/native.almd` | a native tool or check: nautra's grants turned into one request to Porta's sandbox (`porta_sandbox`, a dependency), and the hidden `__native` entry that applies it |
| `src/auth.almd` | `--auth`: what a scheme is — the question it is asked about a request and the answer it gives |
| `src/authenticator.almd` | the schemes there are, a grant resolved by its scheme, and the hidden `__auth` entry that answers the engine of a served run |
| `src/auth_sigv4.almd` | the `sigv4` scheme: its words, the host's credentials, what is signed (the signing is the `sigv4` library, a dependency). The only file that knows AWS |
| `src/runs.almd` | background runs: the record, the log, stop and remove |
| `src/engine.almd` | every `@extern` into the native side, and the request document a run is decided into |
| `src/host.almd` | a run that ends, on Almide's `wasmhost`: the guest's settings read from the request, and what wasmhost asks about each socket, name lookup and outgoing request — grants, secrets, `--auth`, the tools endpoint at `tools.nautra`, call budgets, checks |
| `src/reach.almd` | where a run may connect and where a granted name may lead: address ranges, the refused ranges, what a refusal says; the `NAUTRA_TEST_RESOLVE` test hook |
| `src/audit.almd` | `--audit`: one JSON line per decision |
| `src/journal.almd` | `--record`: the exchanges of a run, replayed or resumed |
| `src/jsontext.almd` | JSON written as the records always were: keys sorted, serde_json's escapes |
| `native/engine.rs` | a run that serves, applied to wasmtime; the guest's view of the host, built from the request; three stopgaps for `src/host.almd` (a flushed append, JSON Schema, a native tool) |
| `native/engine/outbound.rs` | outbound `wasi:http` of a served run: destinations, secrets, requests authenticated as the host, the audit record |
| `native/engine/resolve.rs` | the checks of `src/reach.almd` for a served run, and the connection made to a checked address |
| `native/engine/auth.rs` | for a served run: starts nautra once more to say how a request is authenticated, and asks it over a pipe |
| `native/engine/native.rs` | starts nautra once more for a native tool or check and collects its output |
| `native/engine/tools.rs` | the MCP endpoint at `tools.nautra` of a served run; a tool call is a captured run |
| `native/engine/invoke.rs` | `[invoke]` with a core module or a command component: the guest compiled and linked once at start, a fresh instance from wasmtime's pooling allocator for each request; the threads for runs with no deadline |
| `native/engine/serve.rs` | an HTTP component served on a published address (`-p`); a composition's tools served as MCP (`[mcp]`); a workload run once per request (`[invoke]`) |
| `native/engine/init.rs` | nautra as process 1 (a virtual machine's kernel starts it): waits for children, passes signals on, mounts what is missing, brings up the network, powers off at the end |
| `native/engine/spawn.rs` | `run -d`: nautra started once more with no terminal |
| `native/engine/inspect.rs` | what a `.wasm` file is, without compiling it |
| `examples/` | guest programs in Almide, built to `target/wasm` |

## Build and verify

Native builds need rustc 1.97 or newer on PATH.

```bash
bash scripts/install-almide.sh                          # pinned compiler -> .tools/almide
.tools/almide/almide check src/main.almd
.tools/almide/almide test                               # unit tests, under a second
.tools/almide/almide build src/main.almd -o target/nautra
bash scripts/build-examples.sh
python3 scripts/integration.py target/nautra
```

Push and pull are checked only when a scratch registry is named:

```bash
docker run -d --name nautra-test-registry -p 127.0.0.1:5057:5000 registry:2
NAUTRA_TEST_REGISTRY=localhost:5057 python3 scripts/integration.py target/nautra
```

## Releasing

```bash
# src/help.almd VERSION and almide.toml version say X.Y.Z, on main
git tag vX.Y.Z && git push origin vX.Y.Z
```

`.github/workflows/release.yml` builds on Linux x86-64, Linux arm64 and macOS
arm64, runs the integration suite against each binary on the machine that
built it, and publishes the three archives with their checksums as a
prerelease, plus `ghcr.io/aid-on/nautra:X.Y.Z` for linux/amd64 and
linux/arm64 (`Dockerfile`, made from the tested binaries, each run before the
push). A pull request that touches the workflow or the Dockerfile runs all of
it and publishes nothing. The released binaries are built with `--release
--target-cpu portable`, and the Linux ones with `--target linux-musl` besides:
they are linked statically, need nothing of the system, and allocate with
mimalloc (`native/engine.rs`), without which a static build runs a guest
about twice as slowly. CI builds the same way.

## Invariants

- A workload starts with nothing. A new capability is a new grant on `run`,
  never a default.
- Nothing an image says about itself opens anything. `[wants]` is displayed.
- No word reaches this machine, the networks around it or cloud metadata
  (`grants.NOT_PUBLIC`): not a granted name, not `*`, not `public`. Those
  addresses are reached only by a grant that writes them out, an address or
  a range (`0.0.0.0/0` and `::/0` included), and a refusal says which one.
- A blob is checked against its digest wherever it is used: pulled, read,
  pushed, run.
- Text that came from an image or a registry is stripped of control
  characters before it is printed.
- Nautra's own code confines Wasm only. A native command is confined by
  Porta's sandbox, which is a dependency and is changed in Porta, never
  copied here; an entry the sandbox cannot hold to its words is refused,
  never run more openly. Nothing Wasm may come to need it.
- A name without a registry is never sent anywhere.
- Tools and agents are never published beyond loopback without the file
  saying who may call: a token, or `open = true`.
- An exchange a record shows as begun and not ended is never repeated.
- A secret's real value exists only in the host process: the guest holds a
  placeholder, and no record, log or run file holds the value.
- A request to a destination granted with `--auth` is never sent
  unauthenticated. The credentials are read and used only by nautra's
  answering copy: they are not in a run's request document, and the guest
  holds nothing for them.
- No provider's word is in the engine or in the `--auth` parser. A scheme's
  meaning lives in its own file (`src/auth_*.almd`); adding one changes that
  file and the list in `authenticator.almd`, nothing else.
- Policy stays in Almide. The native side applies a finished request. A
  tool's whole run request is prepared before the workload starts; the
  engine only looks it up by name when the tool is called.
- Every source file carries the header `SPDX-License-Identifier: Apache-2.0`.

## Almide notes

- A local binding named after a module (`option`, `list`, `string`) shadows
  it silently; do not name one that way.
- `[permissions]` in `almide.toml` lists exactly what the program reaches:
  Almide refuses a kind nothing uses, a kind with places but no list, and a
  dependency that reaches anything without `[permissions.of.<package>]`.
  After a change that reaches something new (or stops reaching it), run
  `almide grant --dry-run` and write what it proposes; every place stays
  `"*"`.
- `almide test` prints a capability violation for `src/main.almd` (every
  kind, through `value.__stringify` under `http.set_body_bytes`), runs that
  file on the native lane instead of wasm, and passes; `check` and `grant`
  accept the table (almide/almide#5108). Do not add the
  `[permissions.test]` it proposes.
