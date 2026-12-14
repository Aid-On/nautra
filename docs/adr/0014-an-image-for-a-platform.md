# ADR-0014: An image for a platform that takes containers

Status: proposed, 2026-12-14

Many places a service is deployed take a Linux container image and run
that: Cloud Run, Cloudflare Containers, ECS. Nautra runs there as the
one process of a container, from the image `ghcr.io/aid-on/nautra:X.Y.Z`,
with a workload and a `nautra.toml` put beside it. Today that last step is
Docker's: a Dockerfile of two lines, `FROM` the nautra image and `COPY` the
files, built by a Docker daemon and pushed with Docker's login.

Docker is then in the path for one job, packaging, and nautra has every
part of that job but one. It pulls a Linux image for a chosen architecture
and checks each blob against its digest (`registry.pull`); it pushes a
stored manifest and its blobs (`registry.push`); it holds registry logins on
the host (`nautra login`). What it cannot do is put one more layer on an
image and write the manifest that results.

That this is the whole gap was shown on 2026-12-14, with pqc-litmus (a
service whose probe nautra runs on both Cloudflare Containers and Cloud
Run). crane, run as a Linux image under `nautra run --linux`, appended the
probe's layer to the nautra image, set the command and pushed the result to
the Cloudflare registry and to Artifact Registry; both platforms run it.
It needed nautra 0.6.2 (#126: an empty upload request kept its
`Content-Length: 0`), and the same inputs gave the same digest twice. It
also needed crane to hold a registry token, which is what this decision
removes.

## 1. `build --platform linux/ARCH` makes that image

```text
nautra build --platform linux/amd64 -t registry.example.com/app:v1 nautra.toml
nautra push registry.example.com/app:v1
```

`--platform` keeps Docker's meaning, the platform the image is for
(ADR-0008). Today a Linux platform is refused, because nautra builds only
Wasm images; given a `nautra.toml`, it now builds the image that runs that
composition on that platform. Without `--platform`, or with `wasi/wasm`,
`build` packages a `.wasm` file as before.

*Why:* the thing deployed is a composition, not one binary: its workload,
its tools and its grants. `nautra.toml` already is that, and `nautra run -f`
already runs it. The image is how a platform that runs only containers is
handed it.

## 2. What the image is

- **The base** is the nautra image of the version that builds it,
  `ghcr.io/aid-on/nautra:X.Y.Z` for the architecture asked for, pulled and
  checked like any other pull. Another is named with `from = "IMAGE"` in a
  `[build]` table of the `nautra.toml`, for a mirror or for a digest written
  out. It is the base the operator chose; nautra does not look into it.
- **One layer** is added, with the `nautra.toml` and every file it names,
  under `/app`. An image a composition names by registry reference is pulled
  into a store inside that layer, so the container contacts no registry when
  it starts.
- **The command** is `run -f /app/nautra.toml`. The base's entry point
  (`nautra`), user and environment are kept.
- **Nothing else.** No `EXPOSE`, no volume, no environment of the
  composition's: what a run may do is the `nautra.toml` and only that.

*Why:* the image holds what `nautra run -f` needs and nothing it would
apply on its own. The grants stay in one file that is read in one place
(ADR-0001 §2), and a store inside the image is read as any store is: each
blob checked against its digest when it is read (ADR-0001 §5).

## 3. The same inputs build the same image

The files in the layer are owned by root, readable by everyone (`0644`, and
`0755` for directories), and dated `SOURCE_DATE_EPOCH` or the Unix epoch.
The config's dates are the same. The base is pinned by the digest it
resolved to.

*Why:* a deploy can then be checked by rebuilding it, and a build that
changes nothing pushes nothing new.

## 4. Logins stay with nautra

`nautra push` sends the image with the login `nautra login` stored for that
registry. No tool is run to build or push, so no tool holds a token.

*Why:* with crane, the token for Artifact Registry was in a file the guest
read. Nautra's promise is that a workload uses a key without holding it;
packaging does not need a guest at all.

## 5. One platform per image, at first

An image is built for one architecture. An index for several (`--platform
linux/amd64,linux/arm64`) is later work, when a platform that needs it is
in use.

*Why:* the platforms in use take `linux/amd64`, and an index is a second
manifest format to write and to test against registries.

## Not decided here

- **Compression.** Whether the added layer is gzip-compressed or a plain tar:
  plain is simpler and reproducible without care, but whether every target
  registry and platform takes it has to be tried first.
- **A registry tool under `--linux`.** A tool such as crane run under nautra
  still has to hold a login. A scheme for `--auth` that does a registry's
  token exchange on the host (ADR-0004) would remove that; it is a separate
  decision.
