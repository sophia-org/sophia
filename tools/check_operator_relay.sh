#!/bin/bash
# Run from the checkout through cargo-slot sophia. The test uses three
# subordinate UIDs in a fresh user namespace and no network or devices.
set -euo pipefail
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
cargo build --offline --locked -p sophia-factotum -p sophia-factotum-pam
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
timeout 30s bwrap --die-with-parent --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run --clearenv \
  --setenv SOPHIA_TEST_EXECUTABLE "$cli" --setenv SOPHIA_TEST_BUBBLEWRAP /usr/bin/bwrap \
  -- "$unit" --ignored --test-threads=1 protected_live_broker_routes_and_retires_native_metadata | tee "$tmp/broker"
grep -Fq '1 passed; 0 failed' "$tmp/broker"
# The paired reader and protected signer have no endpoints on the host.
timeout 40s bwrap --die-with-parent --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run --clearenv \
  -- "$unit" --test-threads=1 remote_pair | tee "$tmp/pair"
grep -Fq '7 passed; 0 failed' "$tmp/pair"
# Only this private process tree needs to mask the state directory.
cc -O2 -Wall -Wextra -Werror -DSOPHIA_REMOTE tools/assistant_login/login.c -lpam_misc -lpam -lelogind -o "$tmp/manager"
timeout 15s bwrap --unshare-all --die-with-parent --uid 0 --gid 0 --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 \
  --proc /proc --dev /dev --tmpfs /tmp --perms 0700 --tmpfs /installed --chdir /installed --clearenv --cap-add CAP_SYS_ADMIN \
  --ro-bind "$unit" /session -- /session --ignored --nocapture --test-threads=1 ::remote_login::tests::installed_manager 2>&1 | tee "$tmp/installed"
grep -Fxq "protected relay manager passed" "$tmp/installed"
timeout 45s unshare --user --map-auto --map-root-user --net --pid --fork --mount-proc -- \
  /usr/bin/bwrap --die-with-parent --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 --symlink usr/bin /bin \
  --perms 755 --dir /etc --ro-bind /etc/ld.so.cache /etc/ld.so.cache --proc /proc --dev /dev --clearenv --tmpfs /tmp --perms 1777 --tmpfs /device-tmp --chdir /tmp --cap-add CAP_SETUID --cap-add CAP_SETGID \
  --ro-bind "$tmp/passwd" /etc/passwd --ro-bind "$tmp/relay" /relay --ro-bind "$tmp/device" /device --ro-bind "$tmp/device-client" /device-client --ro-bind "$unit" /session --ro-bind "$helper" /pam-helper \
  --ro-bind "$cli" /sophia --ro-bind "$agent" /factotum --bind "$tmp/pam" /tmp/pam --ro-bind "$tmp/pam" /etc/pam.d \
  --perms 1777 --tmpfs /session-tmp --ro-bind "$tmp/operator" /operator --ro-bind "$tmp/observe" /observe --ro-bind "$keys" /keys \
  -- /session --ignored --nocapture --test-threads=1 ::service::protected_relay ::remote_login::tests::registered_logins 2>&1 | tee "$tmp/result"
for mode in thread signed altered permit deny streams registered; do
 grep -Fxq "protected relay $mode passed" "$tmp/result"
done
