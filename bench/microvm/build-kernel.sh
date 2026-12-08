#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds a small guest kernel from Ubuntu's linux-source package (apt install
# linux-source) into out/bzImage-small and out/vmlinux-small: `make tinyconfig`, plus what a guest
# of QEMU's microvm machine needs to boot from an initramfs, print to the
# serial port, reach its virtio network device and run a static program.
# No modules, no PCI, no block devices, no file systems but the ones in memory,
# and no IP_PNP: the first process sets the address from `ip=`, as it must
# with the distribution's kernel, which is built without it. No ACPI either:
# QEMU is run with acpi=off for this kernel and names the virtio device on the
# command line. Without ACPI the kernel cannot power the machine off, so when
# the first process ends the machine halts and QEMU is ended from outside.
#
# The configuration that was used is kept as out/config-small.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/out"
mkdir -p "$out"
tarball="$(ls /usr/src/linux-source-*.tar.bz2 | sort -V | tail -1)"
work="${WORK:-$HOME/kernel-small}"
if [ ! -d "$work/src" ]; then
  mkdir -p "$work"
  tar -xjf "$tarball" -C "$work"
  mv "$work"/linux-source-* "$work/src"
fi
cd "$work/src"
make -s tinyconfig
enable=(
  64BIT PRINTK EARLY_PRINTK TTY SERIAL_8250 SERIAL_8250_CONSOLE
  BLK_DEV_INITRD BINFMT_ELF BINFMT_SCRIPT PROC_FS SYSFS DEVTMPFS TMPFS SHMEM
  MULTIUSER FUTEX EPOLL EVENTFD SIGNALFD TIMERFD POSIX_TIMERS ADVISE_SYSCALLS MEMBARRIER
  HYPERVISOR_GUEST PARAVIRT KVM_GUEST PVH
  NET INET UNIX PACKET NETDEVICES NET_CORE
  VIRTIO_MENU VIRTIO VIRTIO_MMIO VIRTIO_MMIO_CMDLINE_DEVICES VIRTIO_NET
  SMP X86_TSC
)
disable=(ACPI IP_PNP RD_GZIP RD_BZIP2 RD_LZMA RD_XZ RD_LZO RD_LZ4 RD_ZSTD MODULES PCI)
for option in "${enable[@]}"; do scripts/config --enable "$option"; done
for option in "${disable[@]}"; do scripts/config --disable "$option"; done
make -s olddefconfig
# Each wanted option must have survived olddefconfig: a missing dependency
# turns one off without a word.
for option in "${enable[@]}"; do
  grep -q "^CONFIG_$option=y" .config || { echo "CONFIG_$option did not stay on"; exit 1; }
done
make -s -j"$(nproc)" bzImage
cp arch/x86/boot/bzImage "$out/bzImage-small"
# The uncompressed ELF, which QEMU starts at its PVH entry point: no
# decompression and no real-mode setup code.
cp vmlinux "$out/vmlinux-small"
strip "$out/vmlinux-small"
cp .config "$out/config-small"
make -s kernelversion > "$out/bzImage-small.version"
ls -l "$out/bzImage-small"
