#!/bin/bash
# Run from the checkout through cargo-slot sophia. The test uses three
# subordinate UIDs in a fresh user namespace and no network or devices.
set -euo pipefail
test "$(id -u)" -ne 0
: "${CARGO_TARGET_DIR:?run through cargo-slot sophia}"
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
export GOPROXY=off GOTOOLCHAIN=local CGO_ENABLED=0
(
 cd tools/probes/operator_ssh
 test -z "$(gofmt -l .)"
 go test -count=1 -mod=readonly ./internal/...
 go vet -mod=readonly ./...
 go build -buildvcs=false -mod=readonly -o "$tmp/relay" ./cmd/sophia-relay
 go test -buildvcs=false -mod=readonly -c -o "$tmp/device" .
)
cargo test --offline --locked -p sophia-session --features assistant-login,operator-trial --lib --no-run --message-format=json >"$tmp/list"
unit=$(python3 -IS - "$tmp/list" <<'PY'
import json,sys
a,=[entry["executable"] for entry in map(json.loads, open(sys.argv[1])) if entry.get("executable") and entry["target"]["name"]=="sophia_session"]
print(a)
PY
)
sha256sum "$tmp/relay" "$tmp/device" "$unit"
timeout 45s unshare --user --map-auto --map-root-user --net --pid --fork --mount-proc -- \
  /usr/bin/bwrap --die-with-parent --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 --symlink usr/bin /bin \
  --ro-bind /etc/ld.so.cache /etc/ld.so.cache --proc /proc --dev /dev --clearenv --tmpfs /tmp --chdir /tmp --cap-add CAP_SETUID --cap-add CAP_SETGID \
  --ro-bind "$tmp/relay" /relay --ro-bind "$tmp/device" /device --ro-bind "$unit" /session \
  -- /session --ignored --nocapture ::service::protected_relay 2>&1 | tee "$tmp/result"
grep -Fxq 'protected relay thread passed' "$tmp/result"
