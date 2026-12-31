#!/usr/bin/env bash
# Exercise the installer as namespace root on private directories. No host change.
# SOPHIA_XTASK names a built xtask, by absolute path.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
if [[ ${1:-} != --private ]]; then
    exec "${SOPHIA_XTASK:?name a built xtask}" namespace --ro / / --proc /proc --dev /dev \
        --tmpfs /tmp --ro "$here" "$here" --tmpfs /opt --tmpfs /etc/sv --tmpfs "$(realpath /var/service)" \
        --map-root --chdir / -- bash "$here/seat-install-check.sh" --private
fi
run() { /usr/bin/python3 -IS "$here/seat-install.py" "$@"; }
refuse() { if run "$@" >/dev/null 2>&1; then echo "accepted: $*" >&2; exit 1; fi; }
names=(sophia sophia-factotum sophia-factotum-pam sophia-operator-trial operator-agent seat-witness wm manager seat.py desktop.kdl)
mkdir -p /tmp/kit /dev/input/by-id
for name in "${names[@]}"; do echo "$name" >"/tmp/kit/$name"; done
(cd /tmp/kit && sha256sum -- *) >/tmp/sums
ln -s /dev/null /dev/input/by-id/test-event-kbd
key=/dev/input/by-id/test-event-kbd
refuse install /tmp/kit /tmp/sums root "$key"
refuse install /tmp/kit /tmp/sums nobody /dev/null
echo changed >/tmp/kit/wm
refuse install /tmp/kit /tmp/sums nobody "$key"
echo wm >/tmp/kit/wm
touch /tmp/kit/extra
refuse install /tmp/kit /tmp/sums nobody "$key"
rm /tmp/kit/extra
test ! -e /opt/sophia-window-trial
run install /tmp/kit /tmp/sums nobody "$key"
refuse install /tmp/kit /tmp/sums nobody "$key"
base=/opt/sophia-window-trial
test -e /etc/sv/sophia-window-trial/down && test -L /var/service/sophia-window-trial
test "$(stat -c %a "$base/manager" "$base/seat.py" "$base/wm" | tr '\n' ' ')" = "700 600 755 "
test ! -e "$base/state"
refuse case key-expire
run case key-motion
test "$(stat -c %a "$base/state")" = 700 && test "$(cat "$base/state/case")" = key-motion
test "$(readlink "$base/state/keyboard")" = "$key"
# A start that did not finish blocks the next one until reviewed.
touch "$base/state/unfinished" "$base/state/started"
refuse case drag-motion
run case drag-motion --after-unfinished
touch "$base/state/started" "$base/state/enroll"
run case key-lock
test "$(run report)" = "used.0 key-motion unfinished started
used.1 drag-motion started enroll
state key-lock"
run remove
test ! -e "$base" && test ! -L /var/service/sophia-window-trial && test -d /etc/sv/sophia-window-trial
test "$(find /opt -maxdepth 1 -name '.sophia-window-trial-retired-*' -perm 700 | wc -l)" = 1
echo "seat installer checks passed"
