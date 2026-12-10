# nautra port

Say where a background run's ports are published.

## Usage

```text
Usage: nautra port RUN [PORT[/tcp]]

Says where a background run's ports are published: the workload's port,
then the address of this machine. With a port, that one's address alone.
```

## Examples

```text
$ nautra run -d --name web -p 8080:80 web.wasm
$ nautra port web
80/tcp -> 127.0.0.1:8080

$ nautra port web 80
127.0.0.1:8080
```

## See also

[`nautra ps`](ps.md) · [Publishing a port](../../manuals/services.md#publishing-a-port)
