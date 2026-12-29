#!/bin/bash
# Package trusted local test executables for a diskless Linux guest.
set -euo pipefail
umask 077
test "$#" -eq 5 || { echo "usage: $0 KERNEL SUPPLIED RESIDENT C-PEER RUST-PEER" >&2; exit 2; }
test "$(uname -sm)" = 'Linux x86_64' && test "$(id -u)" != 0 || exit 2
here=$(cd "$(dirname "$0")" && pwd)
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
mkdir "$root/image"
image="$root/image"
cc -std=c11 -O2 -Wall -Wextra -Werror -Wpedantic -pthread -static \
    "$here/guest.c" -lrt -o "$image/init"
ln "$image/init" "$image/c"
ln "$image/init" "$image/rust"
cp -L "$1" "$root/kernel"
cp -L "$2" "$image/supplied"
cp -L "$3" "$image/resident"
cp -L "$4" "$image/c-sdk"
cp -L "$5" "$image/rust-sdk"
sha256sum "$@"
(
    cd "$image"
    mkdir proc dev tmp cg usr
    ln -s ../lib64 usr/lib64
    ln -s ../lib64 usr/lib
    ln -s lib64 lib
    chmod 755 init supplied resident c-sdk rust-sdk
    for exe in supplied resident c-sdk rust-sdk; do
        ldd "./$exe"
    done | awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' | sort -u >"$root/libs"
    while read -r lib; do
        test -f "$lib"
        install -D -m 755 "$lib" "./lib64/${lib##*/}"
    done <"$root/libs"
    find . -type d -exec chmod 755 {} +
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$image/init" "$root/initrd"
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
python3 "$here/check.py" "$root/console" --listener
