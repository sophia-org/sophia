#!/usr/bin/env bash
# Build inert files only. No state, account, keyboard selection or service.
set -euo pipefail
: "${CARGO_TARGET_DIR:?run through cargo-slot sophia}"
# KIT [ENABLED_OUTPUT DISABLED_OUTPUT...]. The grant needs exactly one head.
[[ $# != 0 && $# != 2 && $1 == /* && $(id -u) != 0 ]]
for name in "${@:2}"; do [[ $name =~ ^[A-Za-z0-9-]+$ ]]; done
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
if [[ $# -gt 2 ]]; then
    # Strict availability: Session refuses to start unless every name exists.
    {
        echo 'output {'
        echo "    named \"$2\" { enabled #true; }"
        for name in "${@:3}"; do echo "    named \"$name\" { enabled #false; }"; done
        echo '}'
    } >>"$kit/desktop.kdl"
fi
chmod 644 "$kit/desktop.kdl"
cc -O2 -Wall -Wextra -Werror -DSOPHIA_WINDOW_TRIAL tools/assistant_login/login.c \
    -lpam_misc -lpam -lelogind -o "$kit/manager"
cc -O2 -Wall -Wextra -Werror tools/remote_login/seat.c -lX11 -o "$kit/seat-witness"
sdk=vendor/c-desktop-sdk/source/src
cc -std=c11 -O2 -Wall -Wextra -Werror -I"$sdk" tools/qemu_generic_wm.c \
    "$sdk"/wm_files/*.c "$sdk"/wm_session/*.c "$sdk"/nine_p/*.c "$sdk"/launch_auth/*.c -o "$kit/wm"
chmod 755 "$kit"/{manager,seat-witness,wm}
