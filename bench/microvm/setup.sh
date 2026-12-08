#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# What the measuring machine needs from Ubuntu 24.04 (x86-64, with /dev/kvm).
# Everything comes from apt but Rust (rustup, as the release workflow installs
# it) and Almide (scripts/install-almide.sh).
set -euo pipefail
sudo apt-get update
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  qemu-system-x86 musl-tools build-essential cpio python3 curl ca-certificates \
  linux-source flex bison bc libelf-dev libssl-dev
sudo usermod -aG kvm "$USER"
