#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Installs a released nautra: the archive for this machine, checked against
# the release's checksum list, and its one binary put in a directory.
#
#   curl -fsSL https://raw.githubusercontent.com/nautrahq/nautra/main/scripts/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/nautrahq/nautra/main/scripts/install.sh | sh -s -- 0.4.0
#
# With no version it installs the release marked latest, which is one that was
# promoted by hand; while there is none, it says so and a version is named.
# NAUTRA_INSTALL_DIR is where the binary goes (default: ~/.local/bin).
set -eu

repo="nautrahq/nautra"
version="${1:-${NAUTRA_VERSION:-}}"
version="${version#v}"
dir="${NAUTRA_INSTALL_DIR:-$HOME/.local/bin}"

fail() {
  echo "install: $*" >&2
  exit 1
}

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  *) fail "nautra is released for Linux and macOS, not for $(uname -s)" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) fail "nautra is released for x86-64 and arm64, not for $(uname -m)" ;;
esac
[ "$os-$arch" != macos-x86_64 ] || fail "there is no release for macOS on Intel: build from source (https://github.com/$repo#quick-start)"
command -v curl > /dev/null || fail "curl is needed to download the release"

if [ -z "$version" ]; then
  # Where "latest" leads: to a tag when a release is marked latest, and to the
  # list of releases when none is.
  landed=$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest") || fail "cannot reach github.com"
  version=$(printf '%s\n' "$landed" | sed -n 's#.*/releases/tag/v##p')
  [ -n "$version" ] || fail "no release is marked latest yet, so name a version: sh -s -- X.Y.Z (the releases are at https://github.com/$repo/releases)"
fi

asset="nautra-$os-$arch.tar.gz"
base="https://github.com/$repo/releases/download/v$version"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

echo "downloading nautra $version for $os $arch"
curl -fsSL "$base/$asset" -o "$scratch/$asset" || fail "there is no $asset in release v$version"
curl -fsSL "$base/nautra-checksums.sha256" -o "$scratch/checksums" || fail "release v$version has no checksum list"

# The archive is the one the release names, or it is not installed.
wanted=$(awk -v name="$asset" '$2 == name || $2 == "*" name { print $1 }' "$scratch/checksums")
[ -n "$wanted" ] || fail "the checksum list of v$version does not name $asset"
if command -v sha256sum > /dev/null; then
  got=$(sha256sum "$scratch/$asset" | awk '{ print $1 }')
else
  got=$(shasum -a 256 "$scratch/$asset" | awk '{ print $1 }')
fi
[ "$got" = "$wanted" ] || fail "$asset does not match its checksum: expected $wanted, got $got"

tar -xzf "$scratch/$asset" -C "$scratch"
mkdir -p "$dir"
# Moved into place in one step, so a nautra that is running keeps the file it
# started from.
cp "$scratch/nautra-$os-$arch/nautra" "$dir/.nautra.new"
chmod 755 "$dir/.nautra.new"
mv "$dir/.nautra.new" "$dir/nautra"

echo "installed $("$dir/nautra" version) to $dir/nautra"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "$dir is not on your PATH: add it, or run $dir/nautra" ;;
esac
