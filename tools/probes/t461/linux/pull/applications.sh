#!/bin/bash
# Three native clients, --bar LOM CONFIG, or --agent-windows COLOUR_C COLOUR_RS.
# The last ends with one SOPHIA_AGENT_RESULT line. This command boots the disposable guest.
set -euo pipefail
umask 077
[[ $# == 3 ]] || exit 2
mode=()
flags=()
build=(cargo-slot sophia cargo)
# xtask agent-kit runs inside its own slot already. Another would wait for it.
if [[ ${SOPHIA_AGENT_KIT_SLOT-} == 1 && -n ${CARGO_TARGET_DIR-} ]]; then build=(cargo); fi
if [[ $1 == --bar ]]; then
    [[ $2 == /* && -f $2 && -x $2 && $3 == /* && -f $3 && -r $3 ]]
    mode=(--bar)
    flags=(-DTEST_BAR)
elif [[ $1 == --agent-windows ]]; then
    for f in "$2" "$3"; do [[ $f == /* && -f $f && -x $f ]] || exit 2; done
    if cmp -s "$2" "$3"; then exit 2; fi
    mode=(--agent-windows)
    flags=(-DTEST_AGENT_WINDOWS)
else
    for f in "$@"; do [[ $f == /* && -f $f && -x $f ]] || exit 2; done
    if cmp -s "$1" "$2" || cmp -s "$1" "$3" || cmp -s "$2" "$3"; then exit 2; fi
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
if [[ $1 == --bar ]]; then
    install -m 755 "$2" "$image/usr/bin/lom-pull"
    install -m 644 "$3" "$image/bar.kdl"
    sdk=(usr/bin/lom-pull)
    sha256sum "$image/bar.kdl"
elif [[ $1 == --agent-windows ]]; then
    sdk=(usr/bin/colour-c usr/bin/colour-rs)
    install -m 755 "$2" "$image/usr/bin/colour-c"
    install -m 755 "$3" "$image/usr/bin/colour-rs"
else
    sdk=(usr/bin/colour-c usr/bin/colour-rs usr/bin/focus)
    install -m 755 "$1" "$image/usr/bin/colour-c"
    install -m 755 "$2" "$image/usr/bin/colour-rs"
    install -m 755 "$3" "$image/usr/bin/focus"
fi
cc -static -O2 -Wall -Wextra -Werror "${flags[@]}" "$here/applications_init.c" -o "$image/init"
printf '#[path="%s"] pub mod groups;\n' "$here/../slot/groups.rs" > "$root/groups.rs"
rustc --edition=2024 -D warnings --crate-type=rlib --crate-name=t461_slot \
    --cfg t461_slot "$root/groups.rs" -o "$root/libt461_slot.rlib"
"${build[@]}" rustc --offline --locked --profile test --lib -p sophia-session \
    --features native-pixel-pull --message-format=json-render-diagnostics \
    -- --cfg t461_slot --cfg t461_pull --check-cfg 'cfg(t461_pull)' --extern "t461_slot=$root/libt461_slot.rlib" -D warnings >"$root/build"
exe=$(python3 -c '
import json, sys
[test] = [r["executable"] for r in map(json.loads,sys.stdin)
          if r.get("target",{}).get("name") == "sophia_session" and r["profile"]["test"]]
print(test)' <"$root/build")
strip -o "$image/owner" "$exe"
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
    chmod 755 usr/bin/sophia-intake owner init reroot
    for exe in owner "${sdk[@]}"; do
        LC_ALL=C ldd "./$exe" >"$root/deps"
        if grep -q 'not found' "$root/deps"; then
            cat "$root/deps" >&2
            exit 1
        fi
        cat "$root/deps"
    done | awk '{for(i=1;i<=NF;i++)if($i~/^\//) print $i}' | sort -u >"$root/libs"
    while read -r lib; do
        dst="usr/lib/${lib##*/}"
        if [[ -e $dst ]]; then cmp "$lib" "$dst"; else install -m 755 "$lib" "$dst"; fi
    done <"$root/libs"
    find . -type d -exec chmod 755 {} +
    sha256sum init reroot usr/bin/sophia-intake owner "${sdk[@]}"
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
# T461_KVM_LOCK serializes guests with other agents. Builds stay outside it.
${T461_KVM_LOCK:+flock "$T461_KVM_LOCK"} bash "$here/../boot.sh" "$root"
python3 "$here/applications_check.py" "${mode[@]}" "$root/console"
