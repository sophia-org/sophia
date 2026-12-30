#!/bin/bash
# Run from tools/probes/t461/linux/pull. Only boot.sh runs the guest.
set -euo pipefail
umask 077
timing=()
ring=0
mixed=0
pressed=0
placed=0
if [[ $# == 1 && $1 == --mixed ]]; then
    mixed=1
    shift
fi
# Requires the helper placement change. Records how opening a lane behaves.
if [[ $# == 1 && $1 == --placed ]]; then
    placed=1
    shift
fi
if [[ $# == 1 && $1 == --pressed ]]; then
    pressed=1
    shift
fi
if [[ $# == 1 && $1 == --ring ]]; then
    ring=1
    shift
fi
if [[ $# == 2 && $1 == --timing && ($2 == 24 || $2 == 512) ]]; then
    timing=("$2")
    shift 2
fi
test "$#" -eq 0 && test "$(uname -sm)" = 'Linux x86_64' && test "$(id -u)" != 0 || exit 2
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../../.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
image=$root/image
mkdir -p "$image"/{usr/bin,usr/lib,dev,proc,tmp,cg}
if (( ${#timing[@]} )); then
    printf '%s\n' "${timing[0]}" > "$image/timing"
    chmod 444 "$image/timing"
fi
if (( pressed )); then touch "$image/pressed"; fi
if (( placed )); then touch "$image/placed"; fi
cp -L /boot/vmlinuz-6.18.71_1 "$root/kernel"
sha256sum -c <<SUM
23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d  $root/kernel
SUM
build() {
    cc -static -std=c11 -O2 -Wall -Wextra -Werror "$1" -o "$image/$2"
}
build tools/qemu_reroot.c reroot
build "$here/runtime_init.c" init
build "$here/intake.c" usr/bin/sophia-intake
if (( mixed )); then
    export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
    cargo-slot sophia cargo test --locked --offline -p sophia-runtime \
        --lib --features experimental-resident-transfer,experimental-native-frame-transaction \
        --no-run --message-format=json-render-diagnostics >"$root/build"
    test_elf=$(python3 -c '
import json,sys
[test] = [r["executable"] for r in map(json.loads,sys.stdin)
          if r.get("executable") and r["profile"]["test"]
          and r["target"]["name"]=="sophia_runtime"]
print(test)' <"$root/build")
    strip -o "$image/owner" "$test_elf"
    touch "$image/mixed"
elif (( ring )); then
    # Keep the original t448 tests and their measurement boundaries intact.
    cargo-slot sophia cargo test --locked --offline -p sophia-runtime --release \
        --test shell_ring_cpu --test shell_ring_workload --no-run \
        --message-format=json-render-diagnostics >"$root/build"
    python3 - "$root/build" "$image" <<'CODE'
import json
from pathlib import Path
from shutil import copyfile
import sys

image = Path(sys.argv[2])
tests = {r["target"]["name"]: Path(r["executable"])
         for r in map(json.loads, Path(sys.argv[1]).read_text().splitlines())
         if r.get("executable") and r["profile"]["test"]}
for name, path in [("shell_ring_cpu", "owner"), ("shell_ring_workload", "workload")]:
    copyfile(tests[name], image / path)
    (image / path).chmod(0o755)
# cargo embeds CARGO_TARGET_TMPDIR in the CPU test. Mirror only the
# empty output directory inside the image. No host path is mounted.
output = image / tests["shell_ring_cpu"].resolve().parents[2].relative_to("/") / "tmp"
output.mkdir(parents=True)
output.chmod(0o777)
CODE
else
cargo-slot sophia cargo build --offline --locked --release --lib \
    -p sophia-runtime --features test-support,experimental-resident-transfer \
    --message-format=json-render-diagnostics >"$root/build"
artifact() {
    python3 -c '
import json, sys
[lib] = [f for row in map(json.loads,sys.stdin)
     if row.get("target",{}).get("name") == sys.argv[1]
     for f in row["filenames"] if f.endswith(".rlib")]
print(lib)' "$1" < "$root/build"
}
runtime=$(artifact sophia_runtime)
# Cargo may keep each crate in its own directory. Name every one it reported.
mapfile -t search < <(python3 -c '
import json, os, sys
print(*sorted({"-Ldependency=" + os.path.dirname(f) for row in map(json.loads,sys.stdin)
               for f in row.get("filenames", []) if f.endswith((".rlib", ".so"))}), sep="\n")' <"$root/build")
rustc --edition=2024 -O -D warnings "$here/runtime.rs" "${search[@]}" --extern "sophia_runtime=$runtime" \
    --extern "sophia_linux_peer=$(artifact sophia_linux_peer)" \
    --extern "sophia_protocol=$(artifact sophia_protocol)" \
    --extern "rustix=$(artifact rustix)" -o "$image/owner"
fi
(
    cd "$image"
    ln -s usr/lib lib64
    ln -s usr/lib lib
    ln -s lib usr/lib64
    ldd ./owner | awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' | sort -u >"$root/libs"
    while read -r lib; do install -m 755 "$lib" "usr/lib/${lib##*/}"; done <"$root/libs"
    chmod 755 owner usr/bin/sophia-intake
    find . -type d -exec chmod 755 {} +
    if (( ring )); then
        chmod 755 workload
        sha256sum workload
        find . -mindepth 2 -name tmp -type d -exec chmod 1777 {} +
    fi
    sha256sum init reroot owner usr/bin/sophia-intake
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
# T461_KVM_LOCK serializes guests with other agents. Builds stay outside it.
${T461_KVM_LOCK:+flock "$T461_KVM_LOCK"} bash "$here/../boot.sh" "$root"
if (( placed )); then
    grep -Eq '^pull placed open_us=[0-9]+ pressed_open_us=[0-9]+ pressed_frame_us=[0-9]+ warm=24 warm_missed=[0-9]+ final=0$' "$root/console"
    grep -qx 'pull guest complete' "$root/console"
    exit
fi
if (( pressed )); then
    python3 "$here/runtime_pressure_check.py" "$root/console"
    exit
fi
if (( mixed )); then
    grep -qx 'pull mixed attempts=960 accepted=560 stale_generation=80 stale_topology=80 malformed=80 expired=80 cancelled=80 reaped=240 records=2000 final=0' "$root/console"
    for height in 24 512; do
        grep -qx "pull exact height=$height frames=120 events=360 final=0" "$root/console"
    done
    grep -qx 'pull lost source=1 bytes=188416 replacement=permanently-refused' "$root/console"
    grep -q '^test result: ok. 1 passed; 0 failed; 0 ignored;' "$root/console"
    grep -qx 'pull guest complete' "$root/console"
elif (( ring )); then
    grep -q 'test result: ok. 7 passed; 0 failed' "$root/console"
    grep -q 'test result: ok. 1 passed; 0 failed' "$root/console"
    test "$(grep -c 'block_cpu_ns_per_frame' "$root/console")" = 4
    grep -qx 'pull guest complete' "$root/console"
else
    python3 "$here/runtime_check.py" "$root/console" "${timing[@]}"
fi
