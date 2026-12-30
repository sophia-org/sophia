#!/bin/bash
# Build the test driver as data. Only guest PID 1 loads it.
set -euo pipefail
umask 077
dispatch=0
if [[ $# = 1 && $1 = --dispatch ]]; then
    dispatch=1
    shift
fi
test "$#" -eq 0 && test "$(uname -sm)" = 'Linux x86_64' && test "$(id -u)" != 0 || exit 2
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../../.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
headers=/usr/src/kernel-headers-6.18.71_1
image="$root/image"
mkdir -p "$image/usr/bin" "$image/usr/lib" "$root/module"
cp -L /boot/vmlinuz-6.18.71_1 "$root/kernel"
sha256sum -c <<EOF
23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d  $root/kernel
39d5315639867ecf1103e62b5df7851d2b76e3e1d044e1859314d42c51817522  $headers/.config
EOF
cp "$here/copy_lab.c" "$root/module"
echo 'obj-m := copy_lab.o' > "$root/module/Kbuild"
make -s -C "$headers" M="$root/module" W=1 KCFLAGS=-Werror modules
cp "$root/module/copy_lab.ko" "$image"
nm -S -t d "$image/copy_lab.ko" | grep ' lanes$'
build() {
    cc -static -std=c11 -O2 -Wall -Wextra -Werror -Wpedantic -pthread "$here/$1.c" -o "$image/$2"
}
build ../../../../qemu_reroot reroot
cargo_tool=(cargo)
if command -v cargo-slot >/dev/null 2>&1; then
    cargo_tool=(cargo-slot sophia cargo)
fi
if (( dispatch )); then
    cc -static -O2 -Wall -Wextra -Werror -DT461_DISPATCH "$here/init.c" -o "$image/init"
    cc -static -O2 -Wall -Wextra -Werror \
        '-DSOPHIA_TEST_CHILD="namespace_launch::tests::window_dispatch::recipe_transfer_child"' \
        crates/sophia-session/tests/support/lock_rust_bootstrap.c -o "$image/usr/bin/slot-child"
    rustc --edition=2024 -D warnings --crate-type=rlib --crate-name=t461_slot \
        --cfg t461_slot "$here/guest.rs" -o "$root/libt461_slot.rlib"
    "${cargo_tool[@]}" rustc --offline --locked --profile test --lib -p sophia-session \
        --features experimental-resident-transfer --message-format=json-render-diagnostics \
        -- --cfg t461_slot --extern "t461_slot=$root/libt461_slot.rlib" -D warnings >"$root/build"
    exe=$(python3 -c '
import json, sys
[test] = [r["executable"] for r in map(json.loads,sys.stdin)
          if r.get("target",{}).get("name") == "sophia_session" and r["profile"]["test"]]
print(test)' <"$root/build")
    strip -o "$image/owner" "$exe"
    peer=usr/bin/slot-child
else
    build init init
    build peer usr/bin/peer
    peer=usr/bin/peer
    "${cargo_tool[@]}" build --offline --locked --lib -p sophia-runtime \
        --features test-support,experimental-resident-transfer --message-format=json-render-diagnostics >"$root/build"
    artifact() {
        python3 -c '
import json, sys
[lib] = [f for row in map(json.loads,sys.stdin)
         if row.get("target",{}).get("name") == sys.argv[1]
         for f in row["filenames"] if f.endswith(".rlib")]
print(lib)' "$1" < "$root/build"
    }
    runtime=$(artifact sophia_runtime)
    rustc --edition=2024 -D warnings "$here/owner.rs" \
        -L dependency="$(dirname "$runtime")/deps" --extern "sophia_runtime=$runtime" \
        --extern "sophia_protocol=$(artifact sophia_protocol)" -o "$image/owner"
fi
(
    cd "$image"
    mkdir proc dev tmp cg etc
    ln -s usr/lib lib64
    ln -s usr/lib lib
    ln -s lib usr/lib64
    touch etc/ld.so.cache
    install -m 755 /usr/bin/bwrap usr/bin/bwrap
    chmod 755 owner init "$peer"
    for exe in owner usr/bin/bwrap; do
        ldd "./$exe"
    done | awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' | sort -u >"$root/libs"
    while read -r lib; do
        install -m 755 "$lib" "usr/lib/${lib##*/}"
    done <"$root/libs"
    find . -type d -exec chmod 755 {} +
    sha256sum init reroot copy_lab.ko owner "$peer" usr/bin/bwrap
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
bash "$here/../boot.sh" "$root"
if (( dispatch )); then
    python3 "$here/check_dispatch.py" "$root/console"
else
    python3 "$here/check.py" "$root/console"
fi
