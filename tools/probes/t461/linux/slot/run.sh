#!/bin/bash
# Build the test driver as data. Only guest PID 1 loads it.
set -euo pipefail
umask 077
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
build init init
build ../../../../qemu_reroot reroot
build peer usr/bin/peer
set -- cargo build --offline --locked --lib -p sophia-runtime \
    --features test-support,experimental-resident-transfer --message-format=json-render-diagnostics
if command -v cargo-slot >/dev/null 2>&1; then
    set -- cargo-slot sophia "$@"
fi
"$@" > "$root/build"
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
(
    cd "$image"
    mkdir proc dev tmp cg etc
    ln -s usr/lib lib64
    ln -s usr/lib lib
    ln -s lib usr/lib64
    touch etc/ld.so.cache
    install -m 755 /usr/bin/bwrap usr/bin/bwrap
    chmod 755 owner init usr/bin/peer
    for exe in owner usr/bin/bwrap; do
        ldd "./$exe"
    done | awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' | sort -u >"$root/libs"
    while read -r lib; do
        install -m 755 "$lib" "usr/lib/${lib##*/}"
    done <"$root/libs"
    find . -type d -exec chmod 755 {} +
    sha256sum init reroot copy_lab.ko owner usr/bin/{peer,bwrap}
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
bash "$here/../boot.sh" "$root"
python3 "$here/check.py" "$root/console"
