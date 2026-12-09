# Coming from Docker

The commands are the ones you know: `run`, `build`, `images`, `ps`, `logs`,
`stop`, `rm`, `pull`, `push`, `login`. What differs is what is underneath
them, and that changes a handful of habits. This page lists both.

## The differences that matter

**A workload starts with nothing.** A container starts with a filesystem, a
network and whatever the image set up, and you take things away. Here there
is nothing to take away: no directory, no network, no environment, a closed
stdin. What you would have written as `--network none --read-only
--cap-drop ALL` is the default, and it has no flag because there is nothing
to turn off.

**An image opens nothing.** `EXPOSE`, `VOLUME`, `USER` and `ENV` in a
Dockerfile describe a container and also change how it runs. A
[Nautrafile](../reference/nautrafile.md) can say what a workload needs
(`[wants]`), and nautra shows that and applies none of it. The `run` line is
the whole policy.

**An image is one binary.** There is no base image, no layers, no shell, no
package manager and no operating system inside. `build` packages a `.wasm`
file you already compiled; it does not run build steps.

**There is no daemon.** `nautra run` is the process that runs the workload.
`run -d` starts one more such process without a terminal. Nothing runs as
root and nothing listens on a socket.

**There is no default registry.** `nautra pull alpine` contacts nobody. A
name without a registry is local; a registry is always written out
(`ghcr.io/you/app:v1`, `docker.io/you/app:v1`).

**It runs Wasm, not Linux containers.** `nautra pull docker.io/alpine` is
refused: the image has no WebAssembly layer.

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

## What you can stop doing

- Writing `--cap-drop ALL --read-only --network none --security-opt
  no-new-privileges`. That is where a workload starts.
- Scanning a base image for CVEs. There is no base image.
- Building one image per processor architecture. The binary is the same
  for all of them.
- Adding your user to a group that is root in all but name. Nothing here
  runs as root.
