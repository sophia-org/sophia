#!/bin/bash
# From the integrated Sophia root, or from tools/probes/t461/linux/pull.
# The two absolute paths must name trusted local x86-64 test executables.
set -euo pipefail
umask 077
export LC_ALL=C CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=3
if [[ $# != 2 || $1 != /* || $2 != /* || ! -f $1 || ! -x $1 || ! -f $2 || ! -x $2 || $1 -ef $2 ]]; then
    echo "usage: $0 /absolute/pull-c /absolute/pull-rs" >&2
    exit 2
fi
[[ $(uname -sm) == 'Linux x86_64' && $(id -u) != 0 ]] || exit 2
here=$(cd "$(dirname "$0")" && pwd)
if [[ -f $here/../boot.sh ]]; then
    cd "$here/../../../../.."
fi
linux=$PWD/tools/probes/t461/linux
test -f "$linux/boot.sh" && test -f "$linux/pull/intake.c" || exit 2
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
image=$root/image
mkdir -p "$image/usr/bin" "$image/usr/lib"
cp -L /boot/vmlinuz-6.18.71_1 "$root/kernel"
sha256sum -c <<SUM
23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d  $root/kernel
SUM
cc -static -O2 -Wall -Wextra -Werror "$here/shell_init.c" -o "$image/init"
cc -static -O2 -Wall -Wextra -Werror "$linux/pull/intake.c" -o "$image/usr/bin/sophia-intake"
cc -static -O2 -Wall -Wextra -Werror tools/qemu_reroot.c -o "$image/reroot"
install -m 755 /usr/bin/bwrap "$image/usr/bin/bwrap"
install -m 755 "$1" "$image/usr/bin/pull-c"
install -m 755 "$2" "$image/usr/bin/pull-rs"
cmp "$1" "$image/usr/bin/pull-c"
cmp "$2" "$image/usr/bin/pull-rs"
if cmp -s "$image/usr/bin/pull-c" "$image/usr/bin/pull-rs"; then
    echo "expected distinct SDK executables" >&2
    exit 2
fi
cargo-slot sophia cargo test --offline --locked -p sophia-session --lib --no-run \
    --features experimental-resident-transfer,experimental-native-frame-transaction \
    --message-format=json-render-diagnostics >"$root/build"
owner=$(python3 -c '
import json, sys
[test] = [r["executable"] for r in map(json.loads, sys.stdin)
          if r.get("target", {}).get("name") == "sophia_session"
          and r["profile"]["test"] and r.get("executable")]
print(test)' <"$root/build")
strip -o "$image/owner" "$owner"
(
    cd "$image"
    mkdir proc dev tmp cg etc
    install -m 644 /dev/null etc/ld.so.cache
    ln -s usr/lib lib64
    ln -s usr/lib lib
    ln -s lib usr/lib64
    chmod 755 init reroot owner usr/bin/sophia-intake
    for exe in owner usr/bin/bwrap usr/bin/pull-c usr/bin/pull-rs; do
        readelf -lW "$exe" >"$root/headers"
        grep -q ' INTERP ' "$root/headers" || continue
        grep -Eq 'Requesting program interpreter: /(usr/)?lib(64)?/ld-linux-x86-64.so.2]' "$root/headers"
        ldd "./$exe" >"$root/deps"
        cat "$root/deps"
        if grep -q 'not found' "$root/deps"; then exit 1; fi
        awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' "$root/deps" >"$root/libs"
        while read -r lib; do
            dest=usr/lib/${lib##*/}
            if [[ -e $dest ]]; then
                cmp "$lib" "$dest"
            else
                install -m 755 "$lib" "$dest"
            fi
        done <"$root/libs"
    done
    find . -type d -exec chmod 755 {} +
    sha256sum init reroot owner usr/bin/*
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
bash "$linux/boot.sh" "$root"
python3 "$here/shell_check.py" "$root/console"
