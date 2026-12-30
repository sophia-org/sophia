#!/bin/bash
# Build only by default. Explicit --boot uses the stock disposable guest.
set -euo pipefail
umask 077
boot=0
if [[ $# -ge 1 && $1 = --boot ]]; then
    boot=1
    shift
fi
export CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=3
test "$(uname -sm)" = 'Linux x86_64' && test "$(id -u)" != 0 || exit 2
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../../.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
image="$root/image"
mkdir -p "$image/usr/bin" "$image/usr/lib"
cc -O2 -static -Wall -Wextra -Werror "$here/intake.c" -o "$image/usr/bin/sophia-intake"
build() {
    cc -static -std=c11 -O2 -Wall -Wextra -Werror -Wpedantic -pthread "$here/$1.c" -o "$image/$2"
}
build ../../../../qemu_reroot reroot
sdk=()
check=()
if [[ $# == 2 && $1 == /* && $2 == /* && -x $1 && -x $2 && ! $1 -ef $2 ]]; then
    install -m 755 "$1" "$image/usr/bin/pull-c"
    install -m 755 "$2" "$image/usr/bin/pull-rs"
    if cmp -s "$1" "$2"; then exit 2; fi
    sdk=(usr/bin/pull-c usr/bin/pull-rs)
    check=(--peers)
elif (( $# )); then
    exit 2
fi

cc -static -O2 -Wall -Wextra -Werror "$here/init.c" -o "$image/init"
cc -static -O2 -Wall -Wextra -Werror \
    '-DSOPHIA_TEST_CHILD="namespace_launch::tests::window_dispatch::recipe_transfer_child"' \
    crates/sophia-session/tests/support/lock_rust_bootstrap.c -o "$image/usr/bin/slot-child"
printf '#[path="%s"] pub mod groups;\n' "$here/../slot/groups.rs" > "$root/groups.rs"
rustc --edition=2024 -D warnings --crate-type=rlib --crate-name=t461_slot \
    --cfg t461_slot "$root/groups.rs" -o "$root/libt461_slot.rlib"
cargo-slot sophia cargo rustc --offline --locked --profile test --lib -p sophia-session \
    --features experimental-resident-transfer,experimental-native-frame-transaction --message-format=json-render-diagnostics \
    -- --cfg t461_slot --cfg t461_pull --check-cfg 'cfg(t461_pull)' --extern "t461_slot=$root/libt461_slot.rlib" -D warnings >"$root/build"
exe=$(python3 -c '
import json, sys
[test] = [r["executable"] for r in map(json.loads,sys.stdin)
          if r.get("target",{}).get("name") == "sophia_session" and r["profile"]["test"]]
print(test)' <"$root/build")
strip -o "$image/owner" "$exe"
peer=usr/bin/slot-child
sha256sum "$image/init" "$image/owner" "$image/usr/bin/sophia-intake" "$image/$peer"
(( boot )) || exit 0
cp -L /boot/vmlinuz-6.18.71_1 "$root/kernel"
sha256sum -c <<EOF
23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d  $root/kernel
EOF
(
    cd "$image"
    mkdir proc dev tmp cg etc
    ln -s usr/lib lib64
    ln -s usr/lib lib
    ln -s lib usr/lib64
    touch etc/ld.so.cache
    install -m 755 /usr/bin/bwrap usr/bin/bwrap
    chmod 755 usr/bin/sophia-intake owner init "$peer"
    for exe in owner usr/bin/bwrap "${sdk[@]}"; do
        ldd "./$exe"
    done | awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' | sort -u >"$root/libs"
    while read -r lib; do
        install -m 755 "$lib" "usr/lib/${lib##*/}"
    done <"$root/libs"
    find . -type d -exec chmod 755 {} +
    sha256sum init reroot usr/bin/sophia-intake owner "$peer" usr/bin/bwrap "${sdk[@]}"
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
bash "$here/../boot.sh" "$root"
python3 "$here/check.py" "$root/console" "${check[@]}"
