# nautra images

List stored images.

## Usage

```text
Usage: nautra images [-q] [--json]

Lists the images in the local store.

  -q, --quiet         only the names, one to a line
      --json          one JSON object to a line (also --format json)
```

## Examples

```text
$ nautra images
NAME      DIGEST        KIND       SIZE     CREATED
hello:v1  17b567027e03  module     4.2 kB   2026-12-09T09:30:33Z
web:v1    2961dd3ec1bd  component  54.3 kB  2026-12-09T09:30:33Z
```

Only the names, for a script. An image is handled by its name, so names are
what `-q` prints:

```bash
nautra images -q | grep '^scratch/' | xargs nautra rmi
```

As JSON, one object to a line, with `name`, `digest`, `kind`, `size` in
bytes and `created`:

```text
$ nautra images --json
{"name":"hello:v1","digest":"sha256:17b567027e03233c3d8dfc188f36f069794e3cd8b72467fb51795a6404d3d9ba","kind":"module","size":4237,"created":"2026-12-09T09:30:33Z"}
```

`nautra image ls` is the same command.

## See also

[Images](../../manuals/images.md) · [`nautra inspect`](inspect.md)
