#!/bin/bash
# Run from the checkout through cargo-slot sophia. The test uses three
# subordinate UIDs in a fresh user namespace and no network or devices.
set -euo pipefail
if [[ ${1:-} == --private ]]; then
 # The namespace command maps one uid. This test needs three, changes between
 # them and stops their processes, so it builds its root itself: uid 0 of the
 # namespaces below.
 tmp=$2 root=$2/root
 mkdir "$root"
 mount -t tmpfs -o mode=755,nosuid,nodev tmpfs "$root"
 cd "$root"
 mkdir -p usr etc/pam.d proc dev old tmp device-tmp session-tmp
 ln -s usr/lib lib
 ln -s usr/lib lib64
 ln -s usr/bin bin
 show() { [[ -e .$2 ]] || touch ".$2"; mount -o "rbind,$3" "$1" ".$2"; }
 show /usr /usr ro=recursive
 mount -t proc -o nosuid,nodev,noexec proc proc
 mount -t tmpfs -o mode=755,nosuid tmpfs dev
 for name in null zero full random urandom tty; do show "/dev/$name" "/dev/$name" rw; done
 mkdir dev/pts dev/shm
 mount -t devpts -o newinstance,ptmxmode=0666,mode=620,nosuid,noexec devpts dev/pts
 ln -s pts/ptmx dev/ptmx
 ln -s /proc/self/fd dev/fd
 mount -t tmpfs -o mode=755,nosuid,nodev tmpfs tmp
 for name in device-tmp session-tmp; do mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs "$name"; done
 mkdir tmp/pam
 show /etc/ld.so.cache /etc/ld.so.cache ro
 show "$tmp/passwd" /etc/passwd ro
 show "$tmp/pam" /tmp/pam rw
 show "$tmp/pam" /etc/pam.d ro
 for name in relay device device-client operator observe; do show "$tmp/$name" "/$name" ro; done
 show "$3" /session ro
 show "$4" /pam-helper ro
 show "$5" /sophia ro
 show "$6" /factotum ro
 show "$7" /keys ro
 # A chroot would stop the roles from making their own namespaces.
 pivot_root . old
 cd /tmp
 umount -l /old
 rmdir /old
 exec env -i /usr/bin/setpriv --no-new-privs --inh-caps=-all --bounding-set=-all,+setuid,+setgid,+kill -- \
  /session --ignored --nocapture --test-threads=1 ::service::protected_relay ::remote_login::tests::registered_logins
fi
umask 022 # the launcher refuses a relay that others can write
test "$(id -u)" -ne 0
: "${CARGO_TARGET_DIR:?run through cargo-slot sophia}"
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
export GOPROXY=off GOTOOLCHAIN=local CGO_ENABLED=0
(
 cd tools/probes/operator_ssh
 test -z "$(gofmt -l .)"
 go test -count=1 -mod=readonly ./internal/... ./cmd/...
 go vet -mod=readonly ./...
 go build -buildvcs=false -mod=readonly -o "$tmp/relay" ./cmd/sophia-relay
 go build -buildvcs=false -mod=readonly -o "$tmp/device-client" ./cmd/sophia-device
 go build -buildvcs=false -mod=readonly -o "$tmp/operator" .
 go test -buildvcs=false -mod=readonly -c -o "$tmp/device" .
)
cargo build --offline --locked -p sophia-factotum -p sophia-factotum-pam -p xtask
xtask=$CARGO_TARGET_DIR/debug/xtask
agent=$CARGO_TARGET_DIR/debug/sophia-factotum
helper=$CARGO_TARGET_DIR/debug/sophia-factotum-pam
cargo build --offline --locked -p sophia-session --features operator-trial --example sophia-desktop-peer
keys=$CARGO_TARGET_DIR/debug/examples/sophia-desktop-peer
sdk=vendor/c-desktop-sdk/source
make -s -C "$sdk" BUILD="$tmp" "$tmp/libsophia-9p.a"
cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/desktop_peer.c "$tmp/libsophia-9p.a" -o "$tmp/observe"
cargo build --offline --locked -p sophia-cli -p sophia-session --features remote-login --bin sophia --bin sophia-remote-login
cli=$CARGO_TARGET_DIR/debug/sophia
cargo test --offline --locked -p sophia-session --features assistant-login,operator-trial,remote-login --lib --no-run --message-format=json-render-diagnostics >"$tmp/list"
unit=$(python3 -IS - "$tmp/list" <<'PY'
import json,sys
a,=[entry["executable"] for entry in map(json.loads, open(sys.argv[1])) if entry.get("executable") and entry["target"]["name"]=="sophia_session"]
print(a)
PY
)
# Only the namespace launcher can change the two private PAM stacks.
mkdir "$tmp/pam"
echo 'auth required pam_deny.so' >"$tmp/pam/sophia-lock"
printf '%s\n' 'fixture:x:12:12::/session-tmp:/bin/false' 'device:x:13:13::/device-tmp:/bin/false' >"$tmp/passwd"
sha256sum "$tmp/relay" "$tmp/device-client" "$tmp/device" "$tmp/operator" "$tmp/observe" "$keys" "$unit" "$agent" "$helper" "$cli" "$CARGO_TARGET_DIR/debug/sophia-remote-login"
# The child must also be the executable which serves Session's broker.
env -i SOPHIA_TEST_EXECUTABLE="$cli" /usr/bin/timeout 30s "$xtask" namespace --ro / / --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
  -- "$unit" --ignored --test-threads=1 protected_live_broker_routes_and_retires_native_metadata | tee "$tmp/broker"
grep -Fq '1 passed; 0 failed' "$tmp/broker"
# The paired reader and protected signer have no endpoints on the host.
env -i /usr/bin/timeout 40s "$xtask" namespace --ro / / --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
  -- "$unit" --test-threads=1 remote_pair | tee "$tmp/pair"
grep -Fq '7 passed; 0 failed' "$tmp/pair"
# Only this private process tree needs to mask the state directory.
cc -O2 -Wall -Wextra -Werror -DSOPHIA_REMOTE tools/assistant_login/login.c -lpam_misc -lpam -lelogind -o "$tmp/manager"
env -i /usr/bin/timeout 15s "$xtask" namespace --tmpfs / --ro /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 \
  --proc /proc --dev /dev --tmpfs /tmp --tmpfs /installed --ro "$unit" /session --map-root --allow-mount --chdir /installed \
  -- /usr/bin/sh -c 'chmod 0700 /installed && exec "$@"' sh \
  /session --ignored --nocapture --test-threads=1 ::remote_login::tests::installed_manager 2>&1 | tee "$tmp/installed"
grep -Fxq "protected relay manager passed" "$tmp/installed"
timeout 45s unshare --user --map-auto --map-root-user --net --ipc --uts --cgroup --mount --pid --fork --kill-child --mount-proc -- \
  bash "$0" --private "$tmp" "$unit" "$helper" "$cli" "$agent" "$keys" 2>&1 | tee "$tmp/result"
for mode in thread signed altered permit deny streams registered; do
 grep -Fxq "protected relay $mode passed" "$tmp/result"
done
