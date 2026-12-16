# Security

Report a vulnerability privately through GitHub:
**Security → Report a vulnerability** on this repository
(<https://github.com/nautrahq/nautra/security/advisories/new>).

Please do not open a public issue for a vulnerability.

## What counts

Nautra promises that a workload reaches nothing its `run` line did not
grant. Anything that breaks one of the promises in the
[security model](docs/manuals/security.md#what-nautra-promises) is a
vulnerability: a workload that reads a file outside its mounts, reaches an
address it was not granted, learns a secret's value or a registry login, or
runs bytes that do not match the digest they were named by.

What a grant allows is not one. A workload given `--allow-net '*'` can send
what it holds to the public internet, and that is what the grant says.

## Supported versions

Nautra is a pre-release, and a fix is made in the newest release only.
[Releases](https://github.com/nautrahq/nautra/releases) lists them.
