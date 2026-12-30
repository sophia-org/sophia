#!/bin/bash
# Both t461 guest tools supply their own private temporary directory.
set -euo pipefail
test "$#" -eq 1 && test "$(id -u)" != 0 || exit 2
root=$1
# An empty filesystem except for QEMU's dependencies, the read-only
# kernel and initramfs, and a KVM device. No guest host-file shares.
timeout -k 3s 120s env -i PATH=/usr/bin:/bin LANG=C \
    bwrap --die-with-parent --unshare-net --unshare-pid --ro-bind /usr /usr \
    --symlink usr/lib /lib --symlink usr/lib /lib64 --proc /proc --dev /dev \
    --dev-bind /dev/kvm /dev/kvm --ro-bind "$root/kernel" /kernel \
    --ro-bind "$root/initrd" /initrd --tmpfs /tmp -- \
    qemu-system-x86_64 -nodefaults -no-user-config -display none -no-reboot \
    -machine q35,accel=kvm -cpu host -smp 3 -m 2048 -net none -monitor none \
    -serial stdio -kernel /kernel -initrd /initrd \
    -append 'console=ttyS0 quiet loglevel=3 rdinit=/init sophia.t461=disposable panic=-1' </dev/null \
    | stdbuf -oL tr -d '\r' | tee "$root/console"
