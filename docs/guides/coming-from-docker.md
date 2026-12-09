# Coming from Docker

If you use Docker, or Podman, most of what your hands know carries over:
`run`, `build`, `images`, `ps`, `logs`, `stop`, `rm`, `pull`, `push` and
`login` are here and take the options you expect. This page maps each
command and option to what nautra has, and says where the two differ.

Nautra does not replace a container engine. It runs WebAssembly, and a
container runs Linux programs: much of what a container does, a Wasm
workload cannot. [The last section](#what-a-container-does-that-a-workload-here-cannot)
lists that.

## How it differs

**It runs Wasm, not Linux containers.** A program has to be compiled to
WebAssembly to run here, and a container image is refused: `nautra pull
docker.io/alpine` says the image has no WebAssembly layer.

**A workload starts with nothing.** A container starts with a filesystem, a
network and whatever its image set up, and options restrict it. A Wasm
workload starts with no directory, no network, no environment and a closed
stdin, and options open things. `--network none` and `--read-only` have no
counterpart, because that is where a workload starts.

**An image opens nothing.** `EXPOSE`, `VOLUME`, `USER` and `ENV` in a
Dockerfile describe a container and also change how it runs. A
[Nautrafile](../reference/nautrafile.md) can say what a workload needs
(`[wants]`), and nautra shows that and applies none of it. The `run` line is
the whole policy.

**An image is one binary.** There is no base image, no layers, no shell, no
package manager and no operating system inside. `build` packages a `.wasm`
file you already compiled; it does not run build steps.

**There is no daemon.** `nautra run` is the process that runs the workload,
and `run -d` starts one more such process without a terminal.

**There is no default registry.** `nautra pull alpine` contacts nobody. A
name without a registry is local; a registry is always written out
(`ghcr.io/you/app:v1`, `docker.io/you/app:v1`).

## Commands

| Docker | Nautra | |
|---|---|---|
| `docker run IMAGE` | `nautra run IMAGE` | also runs a `.wasm` file directly |
| `docker run -d --name web` | `nautra run -d --name web` | |
| `docker run --rm` | `nautra run --rm` | a foreground run leaves nothing behind anyway |
| `docker build -t app:v1 .` | `nautra build -t app:v1 .` | reads a `Nautrafile`; packages, does not compile |
| `docker images` | `nautra images` | `-q` prints names, `--json` or `--format json` one object to a line |
| `docker inspect X` | `nautra inspect X` | an image, a `.wasm` file, a record or a background run; text unless `--json` |
| `docker tag A B` | `nautra tag A B` | |
| `docker rmi IMAGE` | `nautra rmi IMAGE` | |
| `docker pull` / `push` | `nautra pull` / `push` | the registry is always named |
| `docker login REGISTRY` | `nautra login REGISTRY` | the password comes from stdin, never from the command line |
| `docker logout REGISTRY` | `nautra logout REGISTRY` | |
| `docker ps`, `ps -a` | `nautra ps`, `ps -a` | background runs; `-q` prints ids |
| `docker logs -f --tail 20` | `nautra logs -f -n 20` | `--tail` is accepted too |
| `docker stop -t 5` | `nautra stop -t 5` | SIGTERM, then SIGKILL |
| `docker kill -s HUP` | `nautra kill -s HUP` | |
| `docker start`, `restart` | `nautra start`, `restart` | from the directory the run was started in |
| `docker wait` | `nautra wait` | prints the exit code |
| `docker rm`, `rm -f` | `nautra rm`, `rm -f` | |
| `docker system prune` | `nautra prune -f` | ended runs and unused blobs; without `-f` it only says what would go |
| `docker image ls`, `container ls` | `nautra image ls`, `container ls` | the noun may come first |
| `docker compose up` | `nautra run -f nautra.toml` | one workload and its tools; see below |

These have nothing to stand for, and nautra says so when you type them:

| Docker | Why not | Instead |
|---|---|---|
| `docker exec`, `attach` | a workload is one Wasm instance, with no shell and no second process | `nautra logs -f RUN` |
| `docker cp` | a workload has no filesystem of its own | the directories it was given with `-v` |
| `docker network`, `volume` | there is nothing to create | `--allow-net`, `-v` |
| `docker search` | there is no default registry | name the registry |
| `docker commit`, `diff` | an image is one binary and never changes | `nautra build` |
| `docker save`, `load` | an image moves through a registry | `nautra push`, `nautra pull`; the store at `~/.nautra/store` is a standard OCI image layout |
| `docker stats`, `top` | | `nautra ps`, `nautra inspect RUN` |

## Options of `run`

| Docker | Nautra | |
|---|---|---|
| `-v HOST:CONTAINER[:ro]` | `-v HOST:GUEST[:ro]` | a directory, never a single file or a named volume |
| `-e NAME=VALUE`, `-e NAME` | the same | |
| `--env-file FILE` | the same | |
| `-p 8080:80` | `-p 8080` | one port: a Wasm service has no port of its own to map to |
| `-p 0.0.0.0:8080:80` | `-p 0.0.0.0:8080` | `-p 8080` alone listens on this machine only |
| `-p 6379:6379` for a server that is not HTTP | `--allow-listen 6379` | the workload binds `127.0.0.1:6379` itself; `-p` is for an HTTP component, which nautra listens for |
| `-i` | `-i` | |
| `-t`, `-it` | none | the workload writes to your terminal as it is |
| `-m 64m` | `-m 64m` | a ceiling on the workload's linear memory |
| `--cpus` | `--fuel N`, `--timeout 30s` | a ceiling on instructions, and a deadline |
| `--network none` | the default | |
| `--network host`, `bridge` | `--allow-net HOST:PORT` | each destination is named; `*` is the public internet |
| `--read-only` | `-v …:ro` | nothing is writable unless a mount without `:ro` says so |
| `-w DIR` | none | a workload sees its mounts where they are mounted |
| `--entrypoint` | none | an image is one binary; arguments go after the image |
| `-u USER`, `--privileged`, `--cap-add` | none | there are no users or capabilities inside, only grants |
| `--restart always` | none | `nautra restart RUN`, or the host's supervisor: see [Running an HTTP service](http-service.md) |
| `--pull always` | `nautra pull IMAGE` first | an image that names a registry is pulled when it is not stored yet |

And these have no counterpart in Docker:

| | |
|---|---|
| `--secret NAME@HOST` | a key the workload uses on requests to `HOST` and never holds: see [Secrets](../manuals/secrets.md) |
| `--auth SCHEME@HOST` | requests to `HOST` signed by nautra as the host |
| `--audit FILE` | every network decision of the run, one line of JSON each |
| `--record FILE`, `replay`, `--resume` | a run's exchanges written down and followed again |
| `--fuel N` | a ceiling on executed instructions |

## Dockerfile and Nautrafile

A Dockerfile is a build script. A Nautrafile is a description of a binary
that already exists.

```dockerfile
FROM golang:1.24 AS build
WORKDIR /src
COPY . .
RUN CGO_ENABLED=0 go build -o /app .

FROM scratch
COPY --from=build /app /app
ENV LOG_LEVEL=info
EXPOSE 8080
VOLUME /data
ENTRYPOINT ["/app"]
CMD ["serve"]
```

```bash
GOOS=wasip1 GOARCH=wasm go build -o app.wasm .
```

```toml
# Nautrafile
wasm = "app.wasm"
description = "What it does, for whoever inspects it"

[run]
args = ["serve"]            # CMD: used when the run line gives none

[run.env]
LOG_LEVEL = "info"          # ENV

[wants]                     # shown to whoever runs it; never applied
mounts = ["/data"]          # VOLUME, as a request
net = ["api.example.com:443"]
env = ["API_TOKEN"]
```

There is no `FROM`, no `RUN` and no `COPY`. Files a workload needs at run
time are in a directory given with `-v`, or compiled into the binary.

## Compose

`nautra.toml` is not a Compose file. It describes one workload and the tools
it may call, each a separate image started fresh for every call, with grants
of its own: see [Agents and tools](../manuals/agents.md).

Several long-running services side by side are each their own
`nautra run -d`. They reach each other the way they would reach anything
else, through a granted destination:

```bash
nautra run -d --name api -p 9000 api.wasm
nautra run -d --name web -p 8080 --allow-net 127.0.0.1:9000 -e API=http://127.0.0.1:9000 web.wasm
```

There are no service names to resolve and no network between runs to join.
A file that starts several services together is not there yet.

## What goes away

Some of what running containers asks of you has nothing to stand for here.

- **The hardening flags.** A workload starts where `--network none
  --read-only --cap-drop ALL` would leave a container, and a grant is the
  only way anything is opened.
- **A base image to keep patched.** There is none: an image is the one
  binary.
- **An image for each processor.** The same binary runs on all of them.
- **A daemon, and a group that may talk to it.** `nautra run` is an
  ordinary process of an ordinary user.

## What a container does that a workload here cannot

A container runs any Linux program as it is. A Wasm workload is narrower,
and for many programs a container is the right tool.

- **Existing programs and images.** What is not compiled to WebAssembly does
  not run here: most databases, most servers, anything that needs a part of
  Linux that WASI does not have. There is no catalogue of ready-made images
  to pull.
- **A shell inside.** There is no `exec`, no package manager, and no way to
  look around inside a running workload.
- **Processes and threads.** A workload is one instance. It cannot start
  another program, fork, or start a thread.
- **Any port, mapped anywhere.** An HTTP service exports a handler and
  nautra listens for it. A workload that speaks another protocol listens
  itself, over TCP, on the one address `--allow-listen` names; there is no
  mapping of one port to another, and no UDP yet.
- **Several services from one file.** Nothing starts a set of services
  together or lets them find each other by name.
- **Restarting.** Nothing restarts a run, or starts it after a reboot. That
  is left to the host's supervisor.

What a workload gets in exchange is in
[What Nautra is](../get-started/overview.md).

Docker is a trademark of Docker, Inc. Nautra is not affiliated with it.
