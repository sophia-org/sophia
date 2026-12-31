#!/bin/bash
# Usage: bash desktop.sh RELEASE NIX-CLOSURE BAR-CONFIG NEW-LOG-DIRECTORY MODE [MODE ...]
# Modes are session, intake, boot-session and boot-intake. Use focus alone for the F8 control.
# The archive contains only a fixed package closure and stock guest dependencies.
set -euo pipefail
[[ $# -ge 5 && $UID != 0 && $1 == /nix/store/*-niltempus-desktop-* ]]
for mode in "${@:5}"; do
    [[ $mode =~ ^(boot-)?(session|intake)$ || ( $mode == focus && $# == 5 ) ]]
done
here=$(cd "$(dirname "$0")" && pwd)
release=$1
id=$(sed -n 's/^release_id=//p' "$release/manifest")
[[ $id =~ ^niltempus-[0-9a-f]{20}$ ]]
bin=/opt/sophia-niltempus-desktop/releases/$id/target/release
mkdir -m700 "$4"
log=$(realpath "$4")
root=$(mktemp -d)
trap 'find "$root" -type d -exec chmod u+w {} +; rm -r -- "$root"' EXIT
img=$root/image
mkdir -p "$img"/{usr/{bin,lib,share/fonts,share/X11},etc/pam.d,tmp,sys,run,proc,dev,modules,nix/store,"$bin"}
cp /boot/vmlinuz-6.18.71_1 "$root/kernel"
echo "23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d  $root/kernel" | sha256sum -c -
(cd "$release" && sha256sum -c SHA256SUMS) >"$log/seal"
cp "$release/manifest" "$log"
grep -Fxq "$release" "$2"
while read -r path; do
    [[ $path =~ ^/nix/store/[a-z0-9]{32}-[a-zA-Z0-9_.+?=-]+$ && -d $path ]]
    [[ $path == "$release" ]] || cp -a "$path" "$img/nix/store/"
done < "$2"
cp "$2" "$log/closure"
for name in sophia sophia-factotum sophia-factotum-pam hagia lom bemenu-sophia sophia-{focus-demo,colour-c,colour-rs}; do
    install -m755 "$release/target/release/$name" "$img$bin/"
    cmp "$release/target/release/$name" "$img$bin/$name"
done
(cd "$img$bin" && sha256sum *) > "$log/programs"
printf '%s\n' "$bin" >"$img/binpath"
install -m644 "$3" "$img/bar.kdl"
install -m755 /usr/bin/{udevd,udevadm,xkbcomp} "$img/usr/bin/"
install -m755 /usr/bin/busybox.static "$img/usr/bin/busybox"
install -m644 /usr/share/fonts/TTF/DejaVuSans*.ttf "$img/usr/share/fonts/"
cp -a /usr/lib/udev "$img/usr/lib/"
cp -a /usr/share/xkeyboard-config-2 "$img/usr/share/"
cp -a /usr/share/X11/xkb "$img/usr/share/X11/"
cc -std=c11 -static -O2 "$here/../../../../qemu_reroot.c" -o "$img/reroot"
(
    cd "$img"
    ln -s usr/lib lib64; ln -s usr/lib lib; ln -s lib usr/lib64; ln -s usr/bin bin; ln -s usr/bin sbin
    for name in sh mkdir cat chown chmod mount sleep ls insmod ps grep sed readlink; do ln -s busybox "usr/bin/$name"; done
    touch etc/ld.so.cache
    printf 'root:x:0:0:root:/:/bin/sh\ndemo:x:1000:1000:demo:/tmp/home:/bin/sh\n' >etc/passwd
    printf 'root:x:0:\ndemo:x:1000:\n' >etc/group
    printf 'auth required pam_unix.so\n' >etc/pam.d/sophia-lock
    ldd usr/bin/{udevd,udevadm,xkbcomp} /usr/lib/libpam.so.0 |awk '{for(i=1;i<=NF;i++)if($i~/^\// && $i!~/:$/)print $i}'|sort -u|while read -r f;do install -m755 "$f" "usr/lib/${f##*/}";done
    install -m755 /usr/lib/libpam.so.0 usr/lib/libpam.so.0
    i=0
    for mod in virtio_pci virtio_gpu virtio_input evdev;do modprobe -S 6.18.71_1 --show-depends "$mod";done |awk '/^insmod/&&!seen[$2]++{print $2}'|while read -r f;do
        zstd -dc "$f" >"modules/$(printf %03d "$i")-$(basename "${f%.zst}")"; i=$((i+1))
    done
    find . -path ./nix/store -prune -o -type d -exec chmod 755 {} +
    find . -print0 |sort -z|cpio --null --quiet -o -H newc --owner=0:0 |zstd -q -1 -T2 >"$root/base"
)
# A raw newc header after the zstd frame must start on a four-byte boundary.
truncate -s %4 "$root/base"
# Fixture overlay
mkdir "$root/control"
cc -static -O2 -Wall -Wextra -Werror "$here/desktop_init.c" -o "$root/control/init"
(
    cd "$root/control"
    cp "$here/desktop_core.kdl" core.kdl
    sed "s|@bin@|$bin|g" "$here/desktop.kdl" >desktop.kdl
    if [[ $5 == focus ]]; then
        sed -i '/^shortcut {/a\    bind "Super+F8" "policy:focus-column-first"' desktop.kdl
    fi
    cp "$here/desktop_prep.sh" prep
    cp "$here/desktop_launch.sh" launch
    mkdir -p usr/share
    install -Dm755 /usr/bin/xterm usr/bin/xterm
    ldd /usr/bin/xterm | awk '$3 ~ /^\// {print $3}' | while read -r lib; do install -Dm755 "$lib" "usr/lib/${lib##*/}"; done
    cp -a /usr/share/libinput usr/share/
    chmod 644 *.kdl
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 > "$root/control.cpio"
)
bash "$here/../build-runner.sh" "$root"
series=$log
mkdir "$root/selector"
exec 9>>"$HOME/.local/state/sophia-mini-crunch/t461-kvm.lock"
count=0
rc=0
for mode in "${@:5}"; do
    count=$((count + 1))
    log=$series/$count-$mode
    mkdir "$log"
    cp "$series"/{closure,manifest,programs} "$log/"
    (
        cd "$root/selector"
        echo "$mode" >target
        echo target | cpio --quiet -o -H newc --owner=0:0 > "$root/mode.cpio"
    )
    cat "$root/base" "$root/control.cpio" "$root/mode.cpio" >"$root/initrd"
    sha256sum "$root/initrd" "$root/kernel" > "$log/inputs"
    echo "boot $count $mode"
    flock -w 180 9
    python3 "$here/desktop.py" "$root" "$log/console"
    flock -u 9
    if ! python3 "$here/desktop_check.py" "$log" "$mode" 2>&1 | tee "$log/result"; then
        rc=1
    fi
done
exit "$rc"
