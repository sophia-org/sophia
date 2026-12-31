#!/bin/sh
# Run from a checkout with the locked dependencies available offline.
set -eu
umask 077
cd "$(dirname "$0")/../../.."
test "$(uname -sm)" = 'Linux x86_64'
test "$(id -u)" != 0
tmp=$(mktemp -d)
trap 'rm -f "$tmp/xtask" "$tmp/sender" "$tmp/build" "$tmp/log"; rmdir "$tmp"' EXIT
cc -std=c11 -Wall -Wextra -Werror -Wpedantic -O2 -static \
    tools/probes/t461/confined.c -o "$tmp/sender" -lrt

set -- cargo test --locked --offline -p sophia-runtime --lib --no-run \
    --features experimental-resident-transfer,experimental-native-frame-transaction,test-support \
    --message-format=json-render-diagnostics
if command -v cargo-slot >/dev/null 2>&1; then
    set -- cargo-slot sophia "$@"
fi
"$@" >"$tmp/build"
suite=$(python3 -c '
import sys,json
rows = map(json.loads, sys.stdin)
[binary] = [r["executable"] for r in rows
            if r.get("executable") and r["target"]["name"] == "sophia_runtime"]
print(binary)' <"$tmp/build")
sha256sum "$tmp/sender" "$suite"
# Two queue creation debits at the measured Crunch ABI. The test also
# checks refusal of a third both before and after receiver shutdown.
bash tools/probes/t461/linux/build-runner.sh "$tmp"
rc=0
timeout --kill-after=3s 25s prlimit --msgqueue=33152:33152 -- \
    env -i "$tmp/xtask" namespace --tmpfs / \
    --ro /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 \
    --proc /proc --dev /dev --ro "$tmp/sender" /sender --ro "$suite" /suite \
    --chdir / -- /suite --exact private_transfer::queue_lifetime::writer_lifetime_through_panel_revocation \
    --ignored --test-threads=1 --nocapture >"$tmp/log" 2>&1 || rc=$?
cat "$tmp/log"
test "$rc" -eq 0
grep -q '^test result: ok\. 1 passed; 0 failed;' "$tmp/log"
