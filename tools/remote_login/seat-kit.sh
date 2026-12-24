#!/usr/bin/env bash
# Build inert files only. No state, account, keyboard selection or service.
set -euo pipefail
: "${CARGO_TARGET_DIR:?run through cargo-slot sophia}"
[[ $# == 1 && $1 == /* && $(id -u) != 0 ]]
cd "$(dirname "$0")/../.."
kit=$1
mkdir -m755 "$kit"
# The manager starts `sophia session input-guard`. Only native builds have it.
cargo build --offline --locked -p sophia-cli --features native-session --bin sophia
cargo build --offline --locked -p sophia-factotum -p sophia-factotum-pam
cargo build --offline --locked -p sophia-session --features operator-trial \
    --bin sophia-operator-trial --example sophia-operator-agent
install -s -m755 "$CARGO_TARGET_DIR"/debug/{sophia,sophia-factotum,sophia-factotum-pam,sophia-operator-trial} "$kit"
install -s -m755 "$CARGO_TARGET_DIR/debug/examples/sophia-operator-agent" "$kit/operator-agent"
install -m600 tools/remote_login/seat.py "$kit"
sed 's@/usr/bin/sophia-qemu-generic-wm@/opt/sophia-window-trial/wm@' tools/remote_login/desktop.kdl >"$kit/desktop.kdl"
chmod 644 "$kit/desktop.kdl"
cc -O2 -Wall -Wextra -Werror -DSOPHIA_WINDOW_TRIAL tools/assistant_login/login.c \
    -lpam_misc -lpam -lelogind -o "$kit/manager"
cc -O2 -Wall -Wextra -Werror tools/remote_login/seat.c -lX11 -o "$kit/seat-witness"
sdk=vendor/c-desktop-sdk/source/src
cc -std=c11 -O2 -Wall -Wextra -Werror -I"$sdk" tools/qemu_generic_wm.c \
    "$sdk"/wm_files/*.c "$sdk"/wm_session/*.c "$sdk"/nine_p/*.c "$sdk"/launch_auth/*.c -o "$kit/wm"
chmod 755 "$kit"/{manager,seat-witness,wm}
