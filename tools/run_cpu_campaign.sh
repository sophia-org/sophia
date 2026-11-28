#!/usr/bin/env bash
# Run a prepared crunch CPU campaign from SSH and report its final status there.
set -eu
umask 077
if [[ $# != 1 || $EUID != 0 || ${SUDO_UID:-} != 1000 ]]; then
    echo "Usage: sudo bash $0 <campaign-directory>" >&2
    exit 2
fi
cd -- "$1/ssh"
/usr/bin/python3 -I -B campaign.py --check-only || {
    status=$?
    printf 'CPU test preflight failed (exit %d).\n' "$status" >&2
    exit "$status"
}
set -C
exec 3>launch.log
/usr/bin/chown 1000:1000 /proc/self/fd/3
echo 'CPU test running. This terminal will report completion.'
# The capture survives SSH disconnects. --wait forwards its final exit status.
if /usr/bin/nohup /usr/bin/setsid --fork --wait /usr/bin/python3 -I -B campaign.py </dev/null >&3 2>&1 3>&-; then
    echo 'CPU test complete.'
else
    status=$?
    printf 'CPU test failed (exit %d). Details in %s/launch.log\n' "$status" "$PWD" >&2
    exit "$status"
fi
