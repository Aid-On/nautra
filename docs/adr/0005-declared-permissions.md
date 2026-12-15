# ADR-0005: What the compiler checked, compared with what the run grants

Status: proposed, 2026-12-08

An Almide program says in its manifest what it may do — `[permissions]` in
`almide.toml`: which kinds (`FS.read`, `Net.fetch`, `Env.read`, …) and,
since Almide 0.71, where each reaches (directories, hosts, variable names,
commands). The compiler refuses a program that reaches anything the table
does not write, and a table that writes anything the program does not reach
(ADR-0041 of the Almide repository). Nautra, for its part, gives a workload
exactly what `run` names.

Today the two do not meet. A person running an Almide workload has to read
its manifest — if they have it — and work out the `run` line by hand, and
nothing tells them when the line they wrote opens more than the program was
checked against.

This connects them. Almide writes into the wasm artifact the permissions it
checked the program against; nautra reads them, shows them, and compares
them with the grants of each run. The claim this is meant to support:

> An Almide program's permissions are checked by its compiler. Nautra reads
> what was checked from the artifact, and before a run starts it says which
> of the walls it is about to raise are wider than that, and which declared
> places it is leaving closed. With `--declared-only` it refuses to run
> wider. Every wall it raises is still the run line's.

What would make that false, and what it does not say, are at the end.

## 1. The declaration never grants

`ADR-0001 §2` stands as written: nothing an image says about itself opens
anything. The declaration is read, shown and compared. A run whose line
grants nothing gets nothing, whatever the artifact declares; a run whose
line grants more than the declaration gets what the line grants, and is told.

The declaration is the third thing an image can say about running it, after
`[wants]` (the Nautrafile's) and the imports (`reach`). The three differ in
who wrote them:

| | Written by | Says |
|---|---|---|
| imports | the toolchain, as the binary's own structure | the outer bound: which host interfaces it can ever ask for |
| declaration | the Almide compiler, after its check passed | the kinds and places the program was checked against |
| `[wants]` | the person who built the image | the grants they suggest |

## 2. The same words on both sides

Each kind Almide grants, the `run` option that gives it, and how the two are
compared. A place on the Almide side is as the manifest writes it; a guest
path on nautra's is the second half of `-v`.

| Almide kind | Almide place | `nautra run` | Compared |
|---|---|---|---|
| `FS.read` | `fs.read`: directories | `-v HOST:GUEST:ro` (and `:rw`) | by guest path: a mount must lie inside a declared place |
| `FS.write` | `fs.write`: directories | `-v HOST:GUEST` (read-write) | as above, against the write list |
| `Net.fetch` | `net`: `host` or `host:port`, `"*"` | `--allow-net HOST[:PORT]`; the hosts of `--secret` and `--auth` | by host and port |
| `Net.listen` | none yet (ADR-0041 D2 leaves it open) | `-p` | by kind |
| `Env.read` | `env`: variable names | `-e NAME`, `-e NAME=VALUE`, `--secret NAME@…` | by name |
| `IO.stdin` | — | `-i` | by kind |
| `IO.stdout`, `IO.stderr` | — | always connected | not compared |
| `Env.write` | `env`: variable names | — | not compared: the guest writes its own copy |
| `Time`, `Rand`, `Fan`, `Abort` | — | always available | not compared |
| `Proc` | `proc`: commands | — | declared: reported as something no run can give |
| `KV` | `kv`: store names | — | declared: reported as something no run can give |
| `native` | packages whose native code is built | — | shown only: in a wasm artifact there is no native code to grant |
| `[permissions.except]` | places refused inside a list | — | `env`: a granted name that is excepted is wider; `fs`, `net`: Almide refuses to build a wasm artifact with them (ADR-0041, first implementation) |

The details that decide a comparison:

- **A relative file place is a guest path under `/`.** Almide resolves a
  relative path from the module's working directory; nautra gives a guest
  no other directory to start from. `./data` is compared as `/data`, and
  `.` and `..` are folded first.
- **A mount is inside a place** when its guest path is the place or below
  it. `-v ./d:/data` is within a declared `/data`; `-v /:/` is not.
  Nautra has no write-only mount, so a read-write mount of a directory that
  is declared for writing only is reported as wider by its read.
- **A network grant is inside a place** when the host is the same (letter
  case ignored) and the place names no port or the same one. A grant of
  every port (`--allow-net api.example.com`) is inside only a place with no
  port. `--allow-net *`, `*:PORT` and `public` are inside only `"*"`.
- **Socket and HTTP alike.** Almide's `Net.fetch` covers a TCP connection,
  a name lookup and an HTTP request, and so does `--allow-net`. A secret's
  hosts and an authenticated host are destinations too (ADR-0002, ADR-0004),
  so they are compared as network grants.
- **The environment the image sets itself** (`[run.env]` of a Nautrafile)
  is not a grant: it is data the image carries. It counts as giving a
  declared name, so a variable the image sets is not reported as missing.
- **Limits are not permissions.** `-m`, `--timeout` and `--fuel` have no
  Almide counterpart, and Almide's kinds say nothing of them.

A program's own table and each dependency's table
(`[permissions.of.<package>]`) are declared apart, as Almide judges them.
One process holds them all, so a run is compared with their union.

## 3. Where the declaration travels

In the wasm binary, as one custom section named `almide.permissions` at the
top level of the module or component. Its payload is UTF-8 JSON:

```json
{
  "format": 1,
  "almide": "0.71.0",
  "manifest": "sha256:0365862f…",
  "program": {
    "allow": ["Env.read", "FS.read", "IO.stdout"],
    "fs": { "read": ["./data"], "write": [] },
    "net": [],
    "env": ["GREETING"],
    "proc": [], "kv": [], "native": []
  },
  "packages": [
    { "package": "fetcher", "allow": ["Net.fetch"], "fs": { "read": [], "write": [] },
      "net": ["api.example.com:443"], "env": [], "proc": [], "kv": [], "native": [] }
  ],
  "except": { "fs": [], "net": [], "env": [] }
}
```

- `format` is the version of this layout. A reader that does not know the
  number reads nothing from it.
- `almide` is the compiler that checked the program; `manifest` is the
  SHA-256 of the `almide.toml` bytes it read.
- `allow` holds leaf kinds only (`FS.read`, never `FS`), sorted. A place list
  is as the manifest writes it, but a network place is `host` or
  `host:port` in lower case. `"*"` is every place. A list the manifest does
  not write is `[]`.
- Grants for tests (`[permissions.test]`) are never in it: an artifact holds
  no grant written for tests (ADR-0041 D13).

**Only a passed check writes it.** The section is appended when the
build's `[permissions]` check passed for this program, and by nothing else.
A program the check refuses yields no artifact at all; a program with no
manifest is not checked and its artifact carries no section.

**Why in the binary, and not in the image.** The binary is what Almide
makes and what every runtime is handed; an annotation of nautra's image
would exist only where nautra built the image. A custom section is the
format's own place for data a runtime may ignore, so the artifact still
runs everywhere. And the image digest already covers the binary, so the
declaration and the code it describes travel under one digest (§5).

## 4. What nautra does with it

`nautra inspect` shows the declaration, kind by kind with its places, after
the imports. An artifact with none shows what it showed before.

`nautra run`, and every entry of a composition — the workload, each tool,
each check that is an image — compares the declaration with that entry's
grants before anything starts:

- **Granted wider than declared.** One line on stderr names each grant that
  reaches past the declaration, as the option that gives it:
  `nautra: this run grants more than the image declares: -v ./:/  --allow-net *`.
- **Declared and not granted.** One line names each declared place no grant
  reaches, as the option that would: `nautra: the image declares what this
  run does not grant: -v <dir>:/data:ro  -e GREETING`. This is not a fault
  — a narrower run is always allowed — but it is the likely reason a run
  fails.
- **Exactly granted.** Nothing is printed.
- **`--audit`** gets one record per compared entry, whether or not anything
  differs: `{"kind": "declaration", "decision": "match" | "differs",
  "image": …, "almide": …, "manifest": …, "wider": [...], "ungranted":
  [...]}`, or `"decision": "unused"` and `"trusted": false` with the reason
  when the declaration was not used (§5). Every audit record has a
  `decision`, and this one follows that.
- **No declaration**: nothing is printed or recorded, as before.

**`--declared-only`** refuses, before anything starts, a run whose grants
are wider than its declaration, and a run of an image that has no
declaration nautra can use. It narrows and never opens, so it fits §1; it
is opt-in, because an image built by anything but Almide has nothing to
compare with. Given on the run line of a composition, it holds for the
workload and for every tool and check the composition names.

The comparison is Almide (`src/declaration.almd`). The reader only hands
over the bytes of the section (`declarations` in `src/engine.almd`), as it
hands over the imports.

**Which table a guest declares** is the table of the manifest that governs
its source. A guest kept inside another Almide project, with no
`almide.toml` of its own, is checked against that project's table and
declares it: nautra's own examples, built under nautra's manifest, declare
nautra's permissions. A guest that should declare its own writes its own
manifest (`examples/declared/`).

## 5. What the bytes prove, and what they do not

The declaration is unsigned. Anyone can append a section of that name to
any module, or edit one. So nautra decides what it can from the bytes and
says so where it cannot.

**Not used, and said so**:

- a payload that is not UTF-8 JSON in format 1, or that is missing a key,
  or names a kind Almide does not have;
- more than one section of that name;
- a declaration the binary's own imports contradict: a module that imports
  file system calls (WASI's `path_*`, `fd_prestat_*`, `wasi:filesystem`)
  and declares neither `FS.read` nor `FS.write`, or that imports sockets or
  HTTP and declares neither `Net.fetch` nor `Net.listen`. An Almide build
  imports only what the program reaches, so a mismatch means the section
  does not describe these bytes.

An unused declaration is shown as such by `inspect`, compared as if absent,
and refused by `--declared-only`.

**What the image digest proves.** The digest of a nautra image covers the
wasm layer byte for byte, section included, and nautra checks it before a
run (ADR-0001 §5). So the declaration a run is compared with is the one
that was in the binary when the image was built or pushed: nobody changed
it afterwards, in the store or at a registry.

**What it does not prove**: who wrote the section, that the Almide compiler
wrote it, or that the code beside it is the code that was checked. A
declaration edited to claim more than the program was checked against —
`net = ["*"]` in place of one host — and still consistent with the imports
passes every test above. Two things would close that, and neither is built:

- **A signature** over the artifact by whoever built it, checked against a
  key the person running it trusts. Nautra has no signing yet.
- **Building again.** The declaration names the compiler version and the
  manifest's digest, so whoever has the source can build it with that
  compiler and compare the layer digest. That needs reproducible builds,
  which Almide aims for and nautra does not check.

Until then the comparison is a check against mistakes — a run line wider
than meant — and not against an image built to deceive. `--declared-only`
holds a run to what the image claims, which an author of a hostile image
also writes.

## Out of scope

- **Enforcing the declaration.** Nautra does not narrow a run to it, even
  where it could. The run line stays the whole policy (ADR-0001 §2).
- **Images not built by Almide.** Other toolchains could write the same
  section; nothing here expects them to.
- **Where a name or a link ends up.** Places are compared as written: a
  host name, not the addresses it resolves to; a guest path, not where the
  host directory behind it leads. Resolved addresses are checked at
  connection time by the run's own grants, not by the declaration.
- **The lock file and dependency sources.** The declaration names the
  manifest only. What a dependency's code is, is Almide's question.
- **Native tools and checks** of a composition. They are not wasm and carry
  no declaration; they are confined by their own grants, as before.

## What would make the claim false

- An Almide-built artifact whose declaration is narrower than what the
  program does at run time: a fault in Almide's check, or code linked in
  after it. Nautra cannot see this; Almide's own tests and its certificate
  are where it is caught.
- A run that opens anything because of a declaration.
- A grant wider than the declaration that nautra does not report, or a run
  that `--declared-only` lets through while one is wider.
- A declaration the checks of §5 should have set aside — two sections, a
  payload that does not parse, imports that contradict it — that nautra
  compares with anyway.
- A section in an artifact whose program the compiler did not check, or
  checked against other tables: Almide's tests build programs, read the
  section back and compare it with the manifest.

## Not decided yet

- **Signing**, and which key a run trusts (§5).
- **A place for `Net.listen`**, once Almide gives it one; until then `-p`
  is compared by kind.
- **Showing the declaration at `nautra build`**, so an image's author sees
  what the image will be compared against.
