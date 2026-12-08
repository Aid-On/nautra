#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Runs scripts/host-check.py the way a host would run nautra: as a fresh user
# that is not root and belongs to no other group, on a machine where /dev/kvm
# cannot be used, with every run under strace. Linux only. It uses sudo to
# make the user and to close /dev/kvm to everyone but root, so it is for a
# machine that is thrown away afterwards (CI and release runners).
#
#   bash scripts/host-check-unprivileged.sh target/nautra target/wasm host-check.json
set -euo pipefail
nautra="$1"
wasm="$2"
out="$3"
user=nautra-host-check
id "$user" >/dev/null 2>&1 || sudo useradd --no-create-home --shell /usr/sbin/nologin --user-group "$user"
id "$user"
# No KVM: where the machine has /dev/kvm, only root may use it from here on.
if [ -e /dev/kvm ]; then
  sudo chown root:root /dev/kvm
  sudo chmod 0600 /dev/kvm
  ls -l /dev/kvm
fi
dir=$(mktemp -d /tmp/nautra-host-check.XXXXXX)
cp "$nautra" "$dir/nautra"
for guest in dial env files spin; do
  cp "$wasm/$guest.wasm" "$dir/"
done
cp "$(dirname "$0")/host-check.py" "$dir/"
chmod -R a+rX "$dir"
sudo chown -R "$user:$user" "$dir"
sudo -u "$user" env -i PATH=/usr/bin:/bin HOME="$dir" TMPDIR="$dir" \
  python3 "$dir/host-check.py" "$dir/nautra" --wasm "$dir" --json "$dir/host-check.json" --unprivileged
cp "$dir/host-check.json" "$out"
sudo rm -rf "$dir"
