#!/bin/bash
# Two windows on one connection, one failing helper. Boots the disposable guest.
set -euo pipefail
umask 077
(( $# == 0 )) || exit 2
export CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=3
test "$(uname -sm)" = 'Linux x86_64' && test "$(id -u)" != 0 || exit 2
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../../.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
image="$root/image"
mkdir -p "$image"/{usr/bin,usr/lib,proc,dev,tmp,cg}
cc -O2 -static -Wall -Wextra -Werror "$here/intake.c" -o "$image/usr/bin/sophia-intake"
cc -O2 -static -Wall -Wextra -Werror "$here/window_failure_init.c" -o "$image/init"
cargo-slot sophia cargo rustc --offline --locked --profile test --lib -p sophia-session \
    --features native-pixel-pull --message-format=json-render-diagnostics -- -D warnings >"$root/build"
exe=$(python3 -c '
import json, sys
[test] = [r["executable"] for r in map(json.loads,sys.stdin)
          if r.get("target",{}).get("name") == "sophia_session" and r["profile"]["test"]]
print(test)' <"$root/build")
# Detect a stale libtest build before taking the guest lock. The guest
# still has to report every case and complete both invocations.
"$exe" --list --ignored >"$root/tests"
if [[ $(grep -c '::window_failure::.*: test$' "$root/tests") != 5 ]]; then
    echo "expected five window_failure tests in $exe" >&2
    exit 1
fi
strip -o "$image/owner" "$exe"
cp -L /boot/vmlinuz-6.18.71_1 "$root/kernel"
sha256sum -c <<EOF
23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d  $root/kernel
EOF
(
    cd "$image"
    ln -s usr/lib lib64
    ln -s usr/lib lib
    ln -s lib usr/lib64
    LC_ALL=C ldd ./owner | awk '/not found/{exit 1} {for(i=1;i<=NF;i++)if($i~/^\//) print $i}' >"$root/libs"
    while read -r lib; do install -m 755 "$lib" "usr/lib/${lib##*/}"; done <"$root/libs"
    chmod 755 usr/bin/sophia-intake owner init
    find . -type d -exec chmod 755 {} +
    sha256sum init usr/bin/sophia-intake owner
    find . -print0 | sort -z | cpio --null --quiet -o -H newc --owner=0:0 | gzip -1 >"$root/initrd"
)
# T461_KVM_LOCK serializes guests with other agents. Builds stay outside it.
${T461_KVM_LOCK:+flock "$T461_KVM_LOCK"} bash "$here/../boot.sh" "$root"
for fault in Idle Killed Stalled; do
    [[ $(grep -c "window-failure fault=$fault ended=1 sibling=9 reopened=1 source=kept" "$root/console") == 1 ]]
done
[[ $(grep -c 'window-cancel offer=3 sent=0 next=4 repaired=whole sibling=3' "$root/console") == 1 ]]
grep -q '^test result: ok. 4 passed; 0 failed; 0 ignored;' "$root/console"
grep -q '^test result: ok. 1 passed; 0 failed; 0 ignored;' "$root/console"
[[ $(grep -c 'window-pressure cancelled=3,4 sent=0 next=5 repaired=whole' "$root/console") == 1 ]]
grep -q '^window failure guest complete' "$root/console"
if grep -Eq 'orphan pid|panicked|Oops:|BUG:' "$root/console"; then exit 1; fi
echo 'Verified one window ends for a killed, a stalled and an idle-dead helper,
and a waiting offer is cancelled and its source reused, at its deadline and under measured pressure'
