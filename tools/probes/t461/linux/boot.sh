#!/bin/bash
# The image builders supply a private directory. The desktop driver also
# needs a bidirectional QEMU console for its synthetic keyboard.
set -euo pipefail
[[ $UID != 0 && $1 == /* ]] || exit 2
root=$1
case "${2-}" in
    desktop)
        [[ $# == 2 ]] || exit 2
        limit=100s
        machine=(-smp 4 -m 6144 -device virtio-vga,max_outputs=1
                 -device virtio-keyboard-pci -device virtio-mouse-pci -serial mon:stdio)
        ;;
    ""|serialized)
        [[ $# == 1 || ( $# == 2 && $2 == serialized ) ]] || exit 2
        bash "$(dirname "$0")/build-runner.sh" "$root"
        # The standalone builder takes a Cargo slot. Acquire the guest lock
        # afterwards, in the same order as a caller already holding a slot.
        if [[ ${2-} == serialized && -n ${T461_KVM_LOCK-} ]]; then
            exec 9>>"$T461_KVM_LOCK"
            flock -w 600 9
        fi
        limit=120s
        machine=(-smp 3 -m 2048 -serial stdio)
        ;;
    *) exit 2 ;;
esac
# Only the KVM device is writable from the host. No network or file shares.
boot=(timeout -k 3s "$limit" env -i PATH=/usr/bin:/bin LANG=C
      "$root/xtask" namespace --tmpfs / --ro /usr /usr
      --symlink usr/lib /lib --symlink usr/lib /lib64 --proc /proc --dev /dev
      --rw /dev/kvm /dev/kvm --ro "$root/kernel" /kernel
      --ro "$root/initrd" /initrd --tmpfs /tmp --chdir / --
      /usr/bin/qemu-system-x86_64 -nodefaults -no-user-config -display none -no-reboot
      -machine q35,accel=kvm -cpu host -net none -monitor none "${machine[@]}"
      -kernel /kernel -initrd /initrd
      -append 'console=ttyS0 quiet loglevel=3 rdinit=/init sophia.t461=disposable panic=-1')
if [[ ${2-} == desktop ]]; then
    exec "${boot[@]}"
fi
"${boot[@]}" </dev/null | stdbuf -oL tr -d '\r' | tee "$root/console"
