#!/bin/bash
# A trusted Bemenu ELF and a font. This command boots the disposable guest.
# --named-bar CLIENT instead runs a pull bar on two outputs. CLIENT is the Rust
# SDK's sophia-panel-rs built with experimental-target-pointer. The guest calls
# it sophia-slider-rs. Tested with SDK 141d86edf.
# --agent-bar CLIENT WxH WxH horizontal|vertical runs the same bar on two outputs
# of these sizes. The last line is SOPHIA_AGENT_RESULT and one JSON object.
# --bar-matrix SCENARIO PROFILE C_CLIENT RUST_CLIENT WxH WxH LAYOUT runs each client
# once on two outputs. A host that cannot serve them stops before boot. SCENARIO is
# fixed, loss with legacy only, or without legacy capacity, change, layout, lock, mirror,
# move, pressure or unplug. PROFILE is
# base or pointer (revision 22), or legacy, legacy-off or legacy-host (revision 20,
# with the output bindings compiled in, left out, or with the two-output host too).
set -euo pipefail
umask 077
client=bemenu-sophia check=launcher_check.py features=native-pixel-pull define=() verify=()
sizes() {
    local size
    [[ $3 =~ ^(horizontal|vertical)$ ]] || exit 2
    for size in "$1" "$2"; do
        [[ $size =~ ^([1-9][0-9]{2,3})x([1-9][0-9]{2,3})$ ]] || exit 2
        ((BASH_REMATCH[1] >= 320 && BASH_REMATCH[1] <= 3840)) || exit 2
        ((BASH_REMATCH[2] >= 240 && BASH_REMATCH[2] <= 2160)) || exit 2
    done
}
if [[ ${1-} == --named-bar ]]; then
    [[ $# == 2 && $2 == /* && -f $2 && -x $2 ]] || exit 2
    client=sophia-slider-rs check=named_bar_check.py define=(-DSOPHIA_NAMED_BAR_TEST)
    features+=,native-session,experimental-target-pointer
    shift
elif [[ ${1-} == --agent-bar ]]; then
    [[ $# == 5 && $2 == /* && -f $2 && -x $2 ]] || exit 2
    sizes "$3" "$4" "$5"
    client=sophia-slider-rs check=named_bar_check.py
    define=("-DSOPHIA_AGENT_BAR=\"$3 $4 $5\"") verify=(--agent-bar "$3" "$4" "$5")
    features+=,native-session,experimental-target-pointer
    shift
elif [[ ${1-} == --bar-matrix ]]; then
    [[ $# == 8 && "$2 $3" =~ ^((fixed|loss) (legacy|legacy-off|legacy-host)|(fixed|change|layout|lock|mirror|move|pressure|capacity|unplug) (base|pointer))$ ]] || exit 2
    # These use output 2 at scale 2, or at half its size.
    if [[ $2 == change || $2 == layout || $2 == loss || $2 == unplug ]]; then [[ $7 =~ ^[0-9]+[02468]x[0-9]+[02468]$ ]] || exit 2; fi
    for f in "$4" "$5"; do [[ $f == /* && -f $f && -x $f ]] || exit 2; done
    if cmp -s "$4" "$5"; then exit 2; fi
    sizes "$6" "$7" "$8"
    if [[ $2 == layout || $2 == unplug ]]; then
        (( ${7%x*} >= 400 && ${7#*x} >= 288 )) || exit 2
    fi
    client=sophia-bar-c check=bar_matrix_check.py
    # These take the same words.
    if [[ $2 != fixed ]]; then check=bar_matrix_$2.py; fi
    matrix="$2 $3 $6 $7 $8"
    define=("-DSOPHIA_BAR_MATRIX=\"$matrix\"") verify=("$2" "$3" "$6" "$7" "$8")
    features+=,native-session,native-pixel-popout
    case $3 in
        # The output bindings bring the pointer code along. Base only asks for no pointer.
        base | pointer) features+=,experimental-linux-shell,experimental-output-host ;;
        legacy) features+=,experimental-target-pointer,experimental-output-bindings ;;
        legacy-off) features+=,experimental-target-pointer ;;
        # As the package has it, without the direct shell.
        legacy-host) features+=,experimental-output-host ;;
    esac
    shift 3
else
    [[ $# == 2 && $1 == /* && -f $1 && -x $1 && $2 == /*.ttf && -f $2 ]] || exit 2
fi
export CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=3
test "$(uname -sm)" = 'Linux x86_64' && test "$(id -u)" != 0 || exit 2
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../../.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
image="$root/image"
mkdir -p "$image/usr/bin" "$image/usr/lib" "$image/usr/share/fonts"
cc -O2 -static -Wall -Wextra -Werror "$here/intake.c" -o "$image/usr/bin/sophia-intake"
build() {
    cc -static -std=c11 -O2 -Wall -Wextra -Werror -Wpedantic -pthread "$here/$1.c" -o "$image/$2"
}
build ../../../../qemu_reroot reroot
install -m 755 "$1" "$image/usr/bin/$client"
sdk=("usr/bin/$client")
if [[ $client == sophia-bar-c ]]; then
    install -m 755 "$2" "$image/usr/bin/sophia-bar-rust"
    sdk+=(usr/bin/sophia-bar-rust)
    # Session's input router compiles a keymap.
    cp -rL /usr/share/xkeyboard-config-2 "$image/usr/share/"
    chmod -R a+rX "$image/usr/share/xkeyboard-config-2"
fi
if [[ $client == bemenu-sophia ]]; then
    install -m 644 "$2" "$image/usr/share/fonts/"
else
    # The reconnect fixture opens its profile by the path it was built from.
    mkdir -p "$image$PWD/crates/sophia-session" "$image$PWD/tools/fixtures"
    install -m 644 tools/fixtures/mixed_output_probe.kdl "$image$PWD/tools/fixtures/"
fi
cc -static -O2 -Wall -Wextra -Werror "${define[@]}" "$here/launcher_init.c" -o "$image/init"
cargo=(cargo-slot sophia cargo)
# agent-kit holds the slot already, and a second claim would wait for ever.
if [[ ${SOPHIA_AGENT_KIT_SLOT-} == 1 && -n ${CARGO_TARGET_DIR-} ]]; then cargo=(cargo); fi
"${cargo[@]}" rustc --offline --locked --profile test --lib -p sophia-session \
    --features "$features" --message-format=json-render-diagnostics \
    -- -D warnings >"$root/build"
exe=$(python3 -c '
import json, sys
[test] = [r["executable"] for r in map(json.loads,sys.stdin)
          if r.get("target",{}).get("name") == "sophia_session" and r["profile"]["test"]]
print(test)' <"$root/build")
if [[ $client == sophia-bar-c ]]; then
    # Ask this build itself, before a guest is made or KVM is opened.
    name=live_session::metadata_shell::component_session::reconnect_tests::one_output::matrix::the_host_is_ready
    answer=$(SOPHIA_BAR_MATRIX=$matrix "$exe" --exact "$name" --ignored --nocapture --test-threads=1 2>&1 </dev/null) || {
        printf '%s\n' "$answer" >&2
        echo 'bar-matrix: refused before boot' >&2
        exit 3
    }
    # A filter that matches nothing also exits with success.
    grep -q '^test result: ok\. 1 passed;' <<<"$answer" || exit 3
    # The receipt names a profile, so this build must refuse another one's name.
    read -r _ named rest <<<"$matrix"
    other=legacy
    if [[ $named == legacy ]]; then other=legacy-host; fi
    answer=$(SOPHIA_BAR_MATRIX="fixed $other $rest" "$exe" --exact "$name" --ignored --nocapture --test-threads=1 2>&1 </dev/null) || true
    grep -q "this build is not the one that profile $other names" <<<"$answer" || {
        printf '%s\n' "$answer" >&2
        echo 'bar-matrix: refused before boot' >&2
        exit 3
    }
fi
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
    [[ $client != bemenu-sophia ]] || sha256sum usr/share/fonts/*
    sha256sum init reroot usr/bin/sophia-intake owner "${sdk[@]}"
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
sha256sum "$root/initrd"
if [[ $client == sophia-bar-c ]]; then
    # The guest is not the files' owner. This check is, so look at the modes first.
    private=$(find "$image/usr" "$image/owner" ! -type l \( ! -perm -004 -o -type d ! -perm -001 \))
    if [[ -n $private ]]; then
        printf 'unreadable in the guest: %s\n' "${private//$'\n'/ }" | cut -c1-300 >&2
        echo 'bar-matrix: refused before boot' >&2
        exit 3
    fi
    # The same routed click with a made-up client, on the image's own files alone.
    name=${name%::*}::a_picture_is_read_and_clicked_at_its_place_after_the_flip
    # shellcheck disable=SC2016
    answer=$(env -i TMPDIR=/tmp XDG_RUNTIME_DIR=/tmp unshare -rmn --propagation private sh -ec '
        mount -t tmpfs none "$1/tmp"; mount --rbind /proc "$1/proc"; mount --rbind /dev "$1/dev"
        exec chroot "$1" /owner --exact "$2" --test-threads=1' sh "$image" "$name" 2>&1 </dev/null) &&
        grep -q '^test result: ok\. 1 passed;' <<<"$answer" || {
        printf '%s\n' "$answer" >&2
        echo 'bar-matrix: refused before boot' >&2
        exit 3
    }
fi
bash "$here/../boot.sh" "$root" serialized
python3 -B "$here/$check" "$root/console" "${verify[@]}"
