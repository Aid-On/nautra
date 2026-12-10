# Running an HTTP service

A service here is a component that exports an HTTP handler (`wasi:http`,
0.2 or 0.3). It does not open a port. Nautra listens where `-p` says and
calls the handler for each request.

## Run it

```text
$ nautra run -p 8080:80 web.wasm
nautra: serving on http://127.0.0.1:8080
```

```text
$ curl http://127.0.0.1:8080/tide/pool
GET /tide/pool from a wasm component
```

`-p` names a port of this machine and then the service's own, which is 80,
the port of HTTP. `-p 8080:80` listens on this machine only. To take
connections from elsewhere, write the address out:

```bash
nautra run -p 0.0.0.0:8080:80 web.wasm
```

The service is given what any run is given: nothing, plus what the line
grants. A service that calls an API needs the destination, and usually a
key it should not hold:

```bash
nautra run -p 8080:80 \
  --allow-net db.internal:5432 --allow-net 10.0.0.7:5432 \
  --secret API_KEY@api.example.com \
  --timeout 10s -m 256m \
  ghcr.io/you/web:v1
```

Requests are handled side by side. `--timeout` is a deadline for each
request, not for the service. The service stops on Ctrl-C or SIGTERM, after
which nautra exits.

## In the background

```text
$ nautra run -d --name web -p 8080:80 web.wasm
5398289e5ec8

$ nautra ps
ID            NAME  IMAGE     STATUS   PORT            STARTED
5398289e5ec8  web   web.wasm  running  127.0.0.1:8080  2026-12-09T09:41:38Z

$ nautra logs -f web
nautra: serving on http://127.0.0.1:8080
```

`nautra restart web` stops it and starts it again as it was. A new version
is a new run:

```bash
nautra pull ghcr.io/you/web:v2
nautra rm -f web
nautra run -d --name web -p 8080:80 ghcr.io/you/web:v2
```

See [Background runs](../manuals/background-runs.md).

## Keeping it running

A background run ends with the machine, and nothing starts it again:
nautra has no daemon to do it. A service that must survive a crash and a
reboot is given to the supervisor the host already has. `nautra run`
without `-d` is an ordinary foreground process, which is what a supervisor
wants: it runs until it is told to stop, exits with the service, and writes
to stdout and stderr.

With systemd, as a unit such as `/etc/systemd/system/web.service`:

```ini
[Unit]
Description=web, a Wasm service under nautra
After=network-online.target
Wants=network-online.target

[Service]
User=nautra
Environment=NAUTRA_HOME=/var/lib/nautra
EnvironmentFile=/etc/nautra/web.env
ExecStart=/usr/local/bin/nautra run -p 8080:80 --secret API_KEY@api.example.com ghcr.io/you/web:v1
Restart=always
RestartSec=2

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl enable --now web
journalctl -u web -f
```

The user it runs as needs no privilege and belongs to no special group.
`EnvironmentFile` is where the host variables a `--secret` or `-e NAME`
reads come from; the workload still holds only a placeholder for a secret.
Pull the image once as that user (`sudo -u nautra NAUTRA_HOME=/var/lib/nautra
nautra pull ghcr.io/you/web:v1`), or let the first start pull it.

With launchd on macOS, the same line goes in a `LaunchAgent` with
`KeepAlive` set.

## Behind a proxy

Nautra serves plain HTTP/1.1. TLS, HTTP/2 and anything else that faces the
internet belong to a proxy in front of it (Caddy, nginx, a load balancer),
with the service listening on this machine only, which is the default.

## A workload that is not a service

A program that reads a request on stdin and writes an answer to stdout can
be published without being rewritten as a component: `[invoke]` in a
`nautra.toml` runs it once for each POST. See
[Services](../manuals/services.md#a-workload-run-once-per-request).
