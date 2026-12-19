# ADR-0006: Nautra's Rust moves into Almide

Status: accepted, 2026-12-09

Nautra is written in Almide, and so is everything that decides what a run
may do. What applies a run is about 4,000 lines of Rust in `native/`, reached
through six `@extern` functions in `src/engine.almd`. Each of those lines is
Rust for one reason: Almide could not yet do that piece. None of it is Rust
because Nautra wants it to be.

This decides where that code goes: into Almide, as a language feature, a
standard library module or a runtime module, so that Nautra's own code is
Almide and nothing else. Almide's standard library is itself backed by Rust
where it has to be (its HTTP client, its server, its process handling), and
Almide already carries wasmtime for `almide run --target wasm`. A module that
hosts wasm, serves HTTP or acts as the first process belongs there, written
once and tested with the rest of the language, instead of in each program
that needs it.

## 1. What is Rust today, and what would let it be Almide

Sizes are lines of `native/`. "In Almide" is what Almide's `develop` branch
had on 2026-12-09.

| Rust piece | What it does | Why it is Rust | Almide capability that replaces it | In Almide | Size | Performance risk |
|---|---|---|---|---|---|---|
| `nt_toml_to_json` (`engine.rs`, the `toml` crate) | reads the Nautrafile and `nautra.toml` | Almide has no TOML reader | `toml` module: TOML 1.0 text to a `Value` | on `develop`, not yet released | S | none: read once per command |
| `nt_inspect` (`inspect.rs`, 73, `wasmparser`) | whether a `.wasm` file is a module or a component, its outer imports and exports, and the text of each top-level `almide.permissions` section | Almide has no reader for the wasm binary format | `wasm` module: the header's kind, the outer import and export names of a core module and of a component, and memory types; its custom sections are read by Nautra's own Almide until it returns them (almide/almide#5201) | on `develop`, not yet released | M | none: once per `inspect`, `build`, `-p` |
| `fits_the_pool` (`invoke.rs`, `wasmparser`) | keeps a guest with a 64-bit or shared memory off the pooling allocator | same | the `wasm` module's memory types | no | S | none: once when a service starts |
| JSON Schema (`tools.rs`, the `jsonschema` crate) | checks a tool's input schema when a run starts, and each call's arguments, naming where each one is wrong | Almide has no validator, and the check happens inside the engine, which cannot call Almide | JSON Schema validation of a `Value` (draft 2020-12, every error with its instance path), as Nautra's own module (`src/jsonschema.almd`) rather than a standard library one: JSON Schema is a specification with versions of its own, and Nautra is the only program that needs it | in Nautra | M | low: a tool call already starts an instance (§3) |
| `nt_spawn_self` (`spawn.rs`, 42) | `run -d`: this executable once more, detached, its output appended to a log, in a group of its own | `process.start` keeps the child's output in pipes this process owns, and nothing names the running executable | `process.current_exe()`, and a start that detaches the child with its output going to a file; with `proc = ["."]` naming the program itself (almide/almide#5202) | on `develop` (#5194, #5243), not yet released | S | none |
| global allocator (`engine.rs`, `mimalloc`) | a static Linux build allocates with mimalloc and turns transparent huge pages off for the process | an Almide native build has no allocator setting | a static musl build that allocates with mimalloc, huge pages off unless `MIMALLOC_ALLOW_THP` is set | no | S | must keep: without it a 51 KB guest takes 48 ms to run where it takes 27 ms |
| `NetRule`, `Range`, `Reach` (`engine.rs`, `resolve.rs`, about 220) | which address, on which port, a run may reach; the ranges a name, `*` and `public` do not lead into; what a refusal says | consulted inside wasmtime's socket check and the `wasi:http` hook | address ranges in `net` (a CIDR, whether it holds an address, an IPv4 address written as IPv6 read as itself), called from the hooks of the wasm host module | `net.parse_ip` and `net.lookup_host` yes, ranges no | S | low: once per connection or lookup |
| `lookup.rs` (217) | stands in front of `wasi:sockets/ip-name-lookup` (0.2 and 0.3): refuses a name that was not granted, leaves out addresses a name may not lead to | it replaces part of wasmtime's linker | the wasm host module's name lookup hook | no | M | low |
| `resolve::send` (about 100; `rustls`, `tokio-rustls`, `webpki-roots`) | sends an outbound request to an address that was checked, never to the name again, with the name used for TLS; three timeouts; the response streamed | wasmtime-wasi-http's sender connects by name | `http`: send to given addresses while the URL's host stays the TLS server name and the `Host` header, with connect, first-byte and between-bytes limits | no | M | medium: once per outbound request, and the body must still stream |
| `outbound.rs` (578) | the outgoing `wasi:http` hook: grants, secrets put in place of their placeholders, `--auth`, the audit, `--record` | it implements a wasmtime-wasi-http trait | the wasm host module's outgoing `wasi:http` hook, answered in Almide | no | L | medium: once per outbound request |
| `auth.rs` (99) | asks `nautra __auth` over a pipe how to authenticate a request | the engine cannot call Almide (ADR-0004 §4) | the outgoing hook, which calls `authenticator.almd` directly | no | none left | gains: one pipe exchange fewer per authenticated request |
| `journal.rs` (207) | `--record`: the exchanges of a run, replayed or resumed | it is called from the hooks | the hooks, and an append to a file that is flushed to disk | `fs.append_text` yes, flushing no | S | low |
| `tools.rs` (351) | the MCP endpoint at `tools.nautra`, call budgets, checks, a tool run on a thread of its own | it answers from inside the outgoing hook | the outgoing hook, JSON Schema, and a run started from inside a hook | no | M | low: once per tool call |
| `native.rs` (69) | a native tool or check: this executable once more, the call's arguments on stdin, what it wrote kept up to 1 MiB | it is called from inside the engine | `process.current_exe()`, `process.output` with a `Bytes` stdin and a limit on what is kept, called from the outgoing hook | `process.output` yes; `Bytes` stdin and the limit no | S | none |
| engine core (`engine.rs`, about 450) | one run on wasmtime: an engine per ceiling, guests compiled once and found by their SHA-256, the deadline, the guest's view of the host built from the request, WASI 0.1, 0.2 and 0.3, how the run ended | Almide's standard library cannot host wasm; Almide's own command line embeds wasmtime but no program can use it | wasm host module: engine settings (fuel, epoch interruption, the component model's async ABI); compiling, kept by content hash; WASI and `wasi:http` linked; the guest's context from a record (arguments, environment, standard streams inherited or captured up to a limit, preopened directories read-only or not, sockets behind a check); store limits; a deadline held while the guest computes and while it waits; the end as an exit code, a deadline, fuel used up or a trap | no | XL | high: one call per run, with no extra copying or encoding on the way to the guest |
| `invoke.rs` (473) | `[invoke]`: the guest compiled and linked once, a fresh instance per request from the pooling allocator (1 MiB kept resident, `PAGEMAP_SCAN`), a thread per core for runs with no deadline, the ordinary run when the pool is full or the file changed | same | wasm host module: prepared guests on a pooling allocator with those settings, the runner threads, "the pool is full" as a value; `fs.stat` with the device, the inode and the modification and change times to the nanosecond | no; `fs.stat` has size and a modification time in seconds | L | highest: this path answers 3.3 to 3.5 times as many echo requests as `wasmtime serve` (`bench/docker-comparison/`) |
| `serve.rs`, HTTP component (about 230) | `-p`: a `wasi:http` handler served, an instance per request for 0.2 and a shared one for 0.3, a deadline per request, instances dropped past it, a clean stop on SIGTERM | wasmtime-wasi-http's handler and hyper | wasm host module: serve a `wasi:http` component on an address | no | L | high |
| `serve.rs`, tools and `[invoke]` (about 260) | the server for `/mcp` and `/invocations`: the token, `/ping`, CGI's variables and its answer | hyper; it calls `invoke` | `http.serve_with_limits` answering as fast as hyper does here, calling the host module's prepared run; CGI and the token in Almide | `http.serve_with_limits` yes; equal speed not shown | M | highest, as `invoke.rs` |
| `ports.rs` (254) | `-p HOST:GUEST` for a guest that listens itself: its bind moved to the published address, `local_address` answering the address it asked for (0.5.0) | it replaces part of wasmtime's `wasi:sockets/tcp` | the host module's socket decision answering an address (almide/almide#5197) | no | M | none: once per bind |
| `compiled.rs` (166) | compiled code kept per guest and engine, loaded only from the user's own 0700 directory and 0600 file (ADR-0009, 0.5.0) | it holds wasmtime's serialized code | a compiled-code directory on the host module's guest settings (almide/almide#5198) | no | S | start-up: DuckDB 0.21 s, not 6.2 s, held by the integration suite |
| `scrub.rs` (166) | a secret's real value put back as its placeholder in a response's headers and streamed body (0.5.0) | it wraps the response body wasmtime-wasi-http streams | replacements on a forwarded request (almide/almide#5199) | no | S | a streamed body, no copy kept |
| `files.rs` (59), `nt_append_private`, `nt_write_private` | the audit, the record, a run's log and `run.json` made 0600 and never written through a link (0.5.0) | `fs` has no file mode and no `O_NOFOLLOW` | `fs.append_text_private` (almide/almide#5200); a whole file is that append to a new name, then `fs.rename`. The engine's own record, audit and journal keep `files.rs` until stage 3 | in almide/almide#5245, not yet released | S | none |
| `init.rs` (374) | nautra as process 1: splits in two, waits for every child, passes signals on, powers off; mounts `/proc`, `/sys`, `/dev`; brings up `lo` and the device `ip=` names | system calls Almide does not have | a Linux module for process 1: fork before any thread starts, signals blocked and waited for with a timeout, any child reaped, the child subreaper flag, sync and power off, the boot-time clock; and one for setting up a system: mount, an interface's address, netmask and state, the default route | `process.kill` and `process.pid` only | L | low: the boot path, whose time is measured and must not grow |

The Rust side also holds `serde_json`, `sha2`, `base64`, `http`,
`http-body-util`, `hyper`, `hyper-util` and `tokio` as glue for the rows
above. They go with the rows that use them.

## 2. Stages, easiest first

Each stage is Almide work first, then a Nautra change that drops the Rust
and the `@extern` it replaces. A Nautra change uses only what a released
Almide has, so it waits for the Almide release that carries its feature, and
it is merged only when its CI passes on that release.

1. **Formats.** `toml`, the `wasm` reader, and JSON Schema validation. Nautra
   loses `nt_toml_to_json`, `nt_inspect` and `fits_the_pool` (the service
   is told whether the guest fits, decided in Almide when it starts), and
   the `toml`, `wasmparser` and `jsonschema` crates. JSON Schema is
   validated by Nautra's own Almide module, so that part waits for no
   Almide release. See §3 for where a tool call's arguments are checked
   until stage 3.
2. **Processes, the build, and what later stages stand on.**
   `process.current_exe()` and a detached start (Nautra loses
   `nt_spawn_self`); the mimalloc setting for static builds (Nautra loses
   its allocator and its huge-page code, and the `mimalloc` crate). The
   rest of this stage removes nothing alone and is needed by stage 3:
   address ranges in `net`, a flushed append, file identity and a private append and write in `fs`, a
   `Bytes` stdin and a limit in `process.output`, and sending to given
   addresses in `http`.
3. **Hosting wasm, a run that ends.** The wasm host module: compile, link,
   run a command under limits and a deadline, with the guest's sockets, its
   name lookups and its outgoing `wasi:http` decided by Almide functions the
   module calls, as `http.serve` calls its handler. The module is the
   `wasmhost` package (almide/wasmhost, a dependency). A Wasm run that ends
   is applied in Almide on it (`src/host.almd`): its sockets, its lookups,
   its outgoing requests with secrets, `--auth`, `--only` and the tools
   endpoint, its record and its audit. The Rust that applies the same policy
   stays for the runs that still go through the native engine: a run that
   serves (stage 4); a Linux image's run (ADR-0010, ADR-0013), whose kernel
   imports `nautra_kernel` functions only that engine links; and, until
   wasmhost reports them, a run with `--audit`, whose last line says what
   the run used as only the store can measure it, and a run with `-w`,
   whose working directory wasmhost cannot give a guest yet. So
   `nt_run` stays for a Linux image, and the engine core, `ports.rs`,
   `compiled.rs`, `scrub.rs`, `lookup.rs`, `resolve.rs`, `outbound.rs`,
   `journal.rs`, `tools.rs`, `native.rs` and `auth.rs` stay until both have
   moved.
4. **Serving.** Prepared guests on the pooling allocator, a `wasi:http`
   component served on an address, and `/invocations` and `/mcp` served by
   Almide's HTTP server. Nautra loses `nt_serve`, `serve.rs` and
   `invoke.rs`, and, once a Linux image's run has moved too, the Rust stage
   3 left: the answering copy of ADR-0004 §4 is then no longer needed.
5. **Process 1.** The Linux modules for the first process and for setting up
   a system. Nautra loses `nt_init` and `init.rs`. `native/` is then empty,
   and `[permissions] native` names Porta's sandbox alone.

## 3. A tool call's arguments, until stage 3

The arguments of a tool call arrive inside the engine, in the guest's HTTP
request to `tools.nautra`, and the engine cannot call Almide until stage 3.
In stage 1 the check moves to Almide all the same: the schema is checked
when the run is prepared, and each call's arguments are checked by the copy
of nautra that already answers how a request is authenticated (ADR-0004
§4). That copy is started at the first call that needs it and kept, so a
call costs one exchange over a pipe, next to the run of the tool's image
that the call starts anyway. In stage 3 the outgoing hook calls the check
directly and the copy goes away.

## 4. Speed is kept, and measured at each stage

A stage that touches a path whose speed was measured is held to that
measurement:

- **Stages 1 and 2**: the formats are read once per command. The allocator
  setting is checked by the run time of the 51 KB guest on a static build
  (27 ms with mimalloc, 48 ms without).
- **Stage 3**: a run's start and a guest's computing speed, on the same
  guests, against the release before the stage.
- **Stage 4**: `bench/docker-comparison/` again, echo and the 64 KiB hash, on
  the same machines. `[invoke]` keeps answering at least as many requests,
  as fast, as it does with the Rust it replaces. If Almide's HTTP server
  cannot do that, the host module serves `/invocations` itself, and the
  server is made faster in Almide; Nautra does not keep its own.
- **Stage 5**: the time from the kernel's start to the workload's, under
  `bench/microvm/`.

A stage whose numbers are worse is not merged into Nautra. Its Almide side
is improved until they are not.

## 5. What does not change

- Every decision about what a run may do is in Almide already (ADR-0001).
  This moves the code that applies the decision; the decisions, the grants
  and the audit record stay as they are, and the integration suite is the
  same before and after each stage.
- Porta's sandbox is a dependency with its own native code, and stays one.
  It is Porta's to move, not Nautra's.
- What reaches a guest is still what the run grants, and nothing more: a
  hook written in Almide is held to the same tests as the Rust it replaces.

## Not decided yet

- The names of the Almide modules (`toml`, `wasm`, the wasm host module, the
  Linux ones) are Almide's to settle in its issues and design notes.
- Whether stage 4's servers are Almide's `http.serve` or part of the host
  module depends on the stage 4 measurement.
