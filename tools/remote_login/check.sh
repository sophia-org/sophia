#!/usr/bin/env bash
# Run with cargo-slot sophia. Only QEMU sees the test PAM files and passwords.
set -euo pipefail
umask 022
cd "$(dirname "$0")/../.."
: "${CARGO_TARGET_DIR:?run with cargo-slot sophia}"
test "$(id -u)" -ne 0
if [[ $# == 0 || ( $# == 1 && $1 =~ ^--(vt|seat)$ ) ]]; then
    unset DISPLAY WAYLAND_DISPLAY SSH_AUTH_SOCK XAUTHORITY DBUS_SESSION_BUS_ADDRESS
    exec timeout -k 5s 900s bwrap --die-with-parent --unshare-all --ro-bind / / \
        --proc /proc --dev /dev --dev-bind /dev/kvm /dev/kvm --tmpfs /tmp --tmpfs /run \
        --bind "$CARGO_TARGET_DIR" "$CARGO_TARGET_DIR" --chdir "$PWD" \
        -- bash tools/remote_login/check.sh --private "$@"
fi
[[ $1 == --private && ( $# == 1 || ( $# == 2 && $2 =~ ^--(vt|seat)$ ) ) ]]
[[ -c /dev/kvm && ! -e /dev/dri && ! -e /dev/input ]]
vm=$(mktemp -d /tmp/remote-login.XXXXXXXX)
trap 'rm -rf "$vm"' EXIT
export GOPROXY=off GOWORK=off GOTOOLCHAIN=local GOCACHE="$vm/go-cache" CGO_ENABLED=0
export SOPHIA_QEMU_OUT_DIR="$vm" SOPHIA_QEMU_INITRAMFS="$vm/base.img"
export SOPHIA_QEMU_PINNED_MANIFEST="$vm/manifest" SOPHIA_QEMU_GPU_MODE=software
unset SOPHIA_QEMU_CPU_PGO SOPHIA_QEMU_KERNEL SOPHIA_QEMU_KERNEL_VERSION
cargo build --offline --locked -p sophia-cli -p sophia-session --features remote-login \
    --bin sophia --bin sophia-remote-login
cargo build --offline --locked -p sophia-factotum -p sophia-factotum-pam
if [[ ${2:-} == --seat ]]; then
    cargo build --offline --locked -p sophia-session --features operator-trial \
        --bin sophia-operator-trial --example sophia-operator-agent
else
    cargo build --offline --locked -p sophia-session --features assistant-signer,remote-login --bin sophia-assistant-signer
    cargo build --offline --locked -p sophia-session --features remote-login --example sophia-remote-agent
    cargo build --offline --locked -p sophia-session --features operator-trial --example sophia-desktop-peer
fi
mkdir "$vm/stage"
install -s -m755 "$CARGO_TARGET_DIR"/debug/{sophia,sophia-factotum,sophia-factotum-pam} "$vm/stage"
sha256sum "$vm"/stage/* | tee "$SOPHIA_QEMU_PINNED_MANIFEST"
tools/build_qemu_session_initramfs.sh

# Add a separate archive to the pinned Session guest. The base image also
# supplies the WM, the emergency guard dependencies and the lock service.
q="$vm/extra"
login="$q/opt/sophia-remote-login"
mkdir -p "$login" "$q/root"
for link in lib lib64; do ln -s usr/lib "$q/$link"; done
for link in bin sbin; do ln -s usr/bin "$q/$link"; done
dracut_install=/usr/lib/dracut/dracut-install
modes=(attach human pair credential)
if [[ ${2:-} == --vt ]]; then
    modes=(vt)
    "$dracut_install" -D "$q" -l -a /usr/lib/polkit-1/polkitd \
        /usr/share/dbus-1/system.d/org.freedesktop.PolicyKit1.conf \
        /usr/share/dbus-1/system-services/org.freedesktop.PolicyKit1.service \
        /usr/share/polkit-1/actions/org.freedesktop.login1.policy
    mkdir -p "$q"/{etc,usr/share,usr/local/share}/polkit-1/rules.d
fi
"$dracut_install" -D "$q" -l -a /usr/bin/{ssh-keygen,unix_chkpwd,chvt,python3,dbus-uuidgen,chown,bwrap} \
    /etc/ld.so.cache \
    /usr/libexec/elogind/elogind /usr/lib/security/{pam_elogind,pam_unix}.so \
    /usr/lib/{libseat.so.1,libpam_misc.so.0} /usr/share/dbus-1/system{.d/org.freedesktop.login1.conf,.conf}
py=$(/usr/bin/python3 -IS -c 'import sysconfig; print(sysconfig.get_path("stdlib"))')
"$dracut_install" -D "$q" -l -a -o "$py"/lib-dynload/{_hashlib,_blake2,binascii,_socket,select,fcntl,_posixsubprocess,_struct,math,array,_json,_random,_sha2,_opcode,_heapq,grp,pwd,termios,zlib}*.so
mkdir -p "$q$py"
cp -r "$py"/*.py "$py"/{encodings,json,re,collections,importlib} "$q$py"
if [[ -d "$py/pathlib" ]]; then cp -r "$py/pathlib" "$q$py"; fi
find "$q$py" -name __pycache__ -prune -exec rm -rf {} +
install -m755 tools/remote_login/init.sh "$q/usr/bin/remote-init"
install -m600 tools/remote_login/guest.py "$q/root/guest.py"
if [[ ${2:-} == --seat ]]; then
    modes=(seat)
    login="$q/opt/sophia-assistant-trial"
    mkdir -p "$login" "$q/build"
    install -m755 "$vm/stage/sophia" "$login"
    install -m644 tools/remote_login/desktop.kdl "$login"
    install -s -m755 "$CARGO_TARGET_DIR/debug/sophia-operator-trial" "$login"
    install -s -m755 "$CARGO_TARGET_DIR/debug/examples/sophia-operator-agent" "$q/build/operator-agent"
    touch "$q/build/intent"
    cc -O2 -Wall -Wextra -Werror tools/assistant_login/login.c -lpam_misc -lpam -lelogind -o "$login/manager"
    # The manager passes a pinned sysfs directory as stdin. Python needs a file.
    install -m600 tools/remote_login/seat.py "$login"
    printf '%s\n' '#!/bin/sh' 'exec /usr/bin/python3 -ISBu ../seat.py "$@" </dev/null' >"$login/sophia-assistant-login"
    chmod 755 "$login/sophia-assistant-login"
    cc -O2 -Wall -Wextra -Werror tools/remote_login/seat.c -lX11 -o "$q/usr/bin/seat-witness"
else
    install -m755 "$vm/stage/sophia" "$login"
    install -s -m755 "$CARGO_TARGET_DIR/debug/sophia-remote-login" \
        "$CARGO_TARGET_DIR/debug/sophia-assistant-signer" \
        "$CARGO_TARGET_DIR/debug/examples/sophia-remote-agent" "$login"
    install -m644 tools/remote_login/desktop.kdl "$login"
    cc -O2 -Wall -Wextra -Werror -DSOPHIA_REMOTE tools/assistant_login/login.c \
        -lpam_misc -lpam -lelogind -o "$login/manager"
    cc -O2 -Wall -Wextra -Werror tools/remote_login/witness.c -lX11 -o "$q/usr/bin/remote-witness"
    sdk=vendor/c-desktop-sdk/source
    make -s -C "$sdk" BUILD="$vm/libs" "$vm/libs/libsophia-9p.a"
    cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/desktop_peer.c \
        "$vm/libs/libsophia-9p.a" -o "$q/usr/bin/remote-probe"
    install -s -m755 "$CARGO_TARGET_DIR/debug/examples/sophia-desktop-peer" "$q/usr/bin/remote-probe-rust"
    (cd tools/probes/operator_ssh
     for role in device relay prompt; do
        go build -mod=readonly -buildvcs=false -o "$q/usr/bin/sophia-$role" "./cmd/sophia-$role"
     done)
fi
(cd "$q"
 sha256sum opt/sophia-*/* usr/bin/remote-* root/guest.py
 if [[ -d build ]]; then sha256sum build/operator-agent usr/bin/seat-witness; else sha256sum usr/bin/sophia-*; fi
 find . -print0 | cpio --quiet -0 -o -H newc -R 0:0 | zstd -T2 -1 -q -c >"$vm/overlay")
cat "$vm/base.img" "$vm/overlay" >"$vm/guest.img"
sha256sum "/boot/vmlinuz-$(uname -r)" "$vm/guest.img"
for mode in "${modes[@]}"; do
    runner=()
    if [[ $mode == attach ]]; then runner=(dbus-run-session --); fi
    timeout -k 5s 130s "${runner[@]}" /usr/bin/python3 -ISBu tools/remote_login/exercise.py "$vm/guest.img" "$mode"
done
