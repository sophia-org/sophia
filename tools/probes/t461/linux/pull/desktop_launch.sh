#!/bin/sh
set -eu
export PATH=/usr/bin:/bin HOME=/tmp/home USER=demo LOGNAME=demo XDG_RUNTIME_DIR=/tmp/xdg
export LIBSEAT_BACKEND=noop LP_NUM_THREADS=2 SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE=1
bin=$(cat /binpath)
ms=37000
case $(cat /target) in boot-*) ms=65000;; focus) ms=49000;; esac
exec "$bin/sophia" session run --session-mode=normal --display=:94 --native-scanout \
    --input-seat=seat0 --max-runtime-ms="$ms" --config=/core.kdl \
    --desktop-profile=/desktop.kdl --wm-launch=native \
    "--factotum-agent=$bin/sophia-factotum" "--factotum-pam-helper=$bin/sophia-factotum-pam"
