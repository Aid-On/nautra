# nautra login

Store a login for a registry.

## Usage

```text
Usage: nautra login [-u USER] [--password-stdin] REGISTRY

Stores a login for one registry, after the registry has taken it. It is
offered to that registry only.

  -u, --username USER   the user (or NAUTRA_USERNAME)
      --password-stdin  read the password, or a registry token, from stdin
                        (or set NAUTRA_PASSWORD)

  echo "$TOKEN" | nautra login -u you --password-stdin ghcr.io

Logins are kept in $NAUTRA_HOME/auth.json, readable by you alone, as
base64 and not encrypted. NAUTRA_USERNAME and NAUTRA_PASSWORD, when both
are set, are used for one command in place of a stored login.
```

## Description

The registry is asked whether it takes the login before anything is stored;
a wrong password is refused and nothing is written. A registry that asks
nobody for a login cannot be asked about this one: it is stored, and nautra
says that it was not checked.

The password is never an argument. There is no `-p`.

## Examples

```text
$ echo "$GITHUB_TOKEN" | nautra login -u you --password-stdin ghcr.io
logged in to ghcr.io as you
```

From the environment:

```bash
NAUTRA_USERNAME=you NAUTRA_PASSWORD="$TOKEN" nautra login ghcr.io
```

A wrong password:

```text
$ echo wrong | nautra login -u you --password-stdin ghcr.io
nautra: the registry rejected the login (403)
```

## See also

[Registries](../../manuals/registries.md#logins) · [`nautra logout`](logout.md) ·
[Environment variables and files](../environment.md)
