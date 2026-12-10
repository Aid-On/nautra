# nautra images

List stored images.

## Usage

```text
Usage: nautra images [-q] [--digests] [--no-trunc] [-f FILTER]… [--format FORMAT] [REPOSITORY[:TAG]]

Lists the images in the local store, or the ones of one repository.

  -q, --quiet         only the ids, one to a line
      --digests       the digests too
      --no-trunc      the ids whole
  -f, --filter FILTER reference=PATTERN (* is any run of characters), or
                      dangling=false
      --format FORMAT json, or a template over .Repository .Tag .ID
                      .Digest .CreatedSince .CreatedAt .Size, with `table`
                      in front for a header

An image's id is the start of its digest. Wherever an image is named, its
id does as well: nautra run ID, nautra rmi ID, nautra tag ID NAME.
```

## Examples

```text
$ nautra images
REPOSITORY  TAG  IMAGE ID      CREATED      SIZE
hello       v1   17b567027e03  2 hours ago  4.237kB
web         v1   2961dd3ec1bd  2 hours ago  54.3kB
```

The ids, for a script, one for each image however many names it has. An id
does wherever an image is named:

```bash
nautra images -q --filter 'reference=scratch/*' | xargs nautra rmi -f
```

Fields of their own choosing, or one JSON object to a line:

```text
$ nautra images --format '{{.Repository}}:{{.Tag}} {{.Size}}'
hello:v1 4.237kB
web:v1 54.3kB

$ nautra images --format json hello
{"Repository":"hello","Tag":"v1","Digest":"sha256:17b5…","ID":"17b567027e03","CreatedSince":"2 hours ago","CreatedAt":"2026-12-09T09:30:33Z","Size":"4.237kB"}
```

`nautra image ls` is the same command. What an image is, what it can reach
and what it asks for, is `nautra inspect IMAGE`.

## See also

[Images](../../manuals/images.md) · [`nautra inspect`](inspect.md)
