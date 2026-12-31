#!/bin/sh
# Usage: session.sh SETTINGS NEW-DIRECTORY CELL:CLICKS:QUIET-SECONDS ...
#
# Run as root on the VT of an isolated test session. It gives one short desktop
# session per cell the launch scope a pull build needs, clicks in it and joins
# the records. It uses its own home and runtime directory, so it changes no
# login, profile or installed release.
#
# A packaged pull build accepts only the login's control group, so log out of
# any other pull session first. This refuses to start while one holds the group,
# and that login is refused until this is done.
#
# A cell is bar, popout or both, then optionally -busy or -delayMS, a wait in
# milliseconds before the client paints. SETTINGS sets
# these shell variables; paths are absolute:
#   VT            tty3               the foreground VT, holding nothing else
#   RUN_AS        account            the account that logged in on that VT
#   PROGRAMS      directory          sophia, sophia-factotum, sophia-factotum-pam
#   WM            program            the window manager
#   CLIENT        program            the trial client
#   CLIENT_CONFIG file               its configuration
#   PROBES        directory          holds uinput_desktop.py
#   CONNECTOR     DP-1               the one output to use, at scale 1
#   MODE          1920x1080@60
#   BAR_AT        1880,12            a target in the bar that also opens the popout
#   POPOUT_AT     1732,85            a target in the popout
#   EXTRA_ENV     "NAME=value ..."   how to reach the seat, and anything else;
#                 on elogind or systemd: LIBSEAT_BACKEND=logind XDG_SEAT=seat0
#                 XDG_VTNR=3 XDG_SESSION_ID=the id of the login on that VT
set -eu
# Sophia refuses configuration that others can write.
umask 022
fail() { echo "session.sh: $*" >&2; exit 1; }
[ $# -ge 3 ] || fail 'usage: session.sh SETTINGS NEW-DIRECTORY CELL:CLICKS:QUIET-SECONDS ...'
[ "$(id -u)" = 0 ] || fail 'root required for the control groups'
here=$(cd "$(dirname "$0")" && pwd)
EXTRA_ENV=
. "$1"
out=$2
shift 2
[ "$(cat /sys/class/tty/tty0/active)" = "$VT" ] || fail "$VT is not in the foreground"
uid=$(id -u "$RUN_AS")
[ "$uid" = 1000 ] || fail 'a pull build serves only uid 1000'
base=/sys/fs/cgroup/sophia-pull/u1000
[ ! -e "$base" ] || fail "$base is in use; log out of the other pull session first"
{ grep -w memory "${base%/*}/cgroup.subtree_control" | grep -qw pids; } 2>/dev/null ||
    fail "${base%/*} is not set up; the sophia-pull service creates it"

# scope PATH MIB TASKS TREE USER-MAY-MIGRATE
scope() {
    mkdir "$1"
    echo $(($2 * 1048576)) >"$1/memory.max"
    echo 0 >"$1/memory.swap.max"
    echo "$3" >"$1/pids.max"
    if [ "$4" = 1 ]; then echo '+memory +pids' >"$1/cgroup.subtree_control"; fi
    if [ "$5" = 1 ]; then chown "$uid" "$1/cgroup.procs"; fi
}
leaves() {
    for n in $(seq 1 "$2"); do scope "$1/p$n" "$3" 24 0 1; done
}
drop() {
    [ -e "$base" ] || return 0
    echo 1 >"$base/cgroup.kill"
    for _ in $(seq 1 50); do
        if grep -q '^populated 0' "$base/cgroup.events"; then break; fi
        sleep 0.1
    done
    find "$base" -depth -type d -exec rmdir {} \;
    [ ! -e "$base" ] || { echo "session.sh: $base could not be removed" >&2; return 1; }
}
clicker=
ran=
finish() {
    if [ -n "$clicker" ]; then kill "$clicker" 2>/dev/null || :; fi
    drop || :
    echo "session.sh: finished cells:${ran:- none}"
}
trap finish EXIT
trap 'exit 1' INT TERM HUP

mkdir -p "$out"
for spec; do
    cell=${spec%%:*} rest=${spec#*:}
    clicks=${rest%%:*} quiet=${rest#*:}
    surface=${cell%%-*}
    at=$BAR_AT open= surfaces=$surface low=1.0 high=1.5 most=1600
    case $cell in
        bar|bar-busy|bar-delay[0-9]*) ;;
        popout|popout-busy|popout-delay[0-9]*) at=$POPOUT_AT open="--open $BAR_AT" ;;
        both|both-busy|both-delay[0-9]*) at=$POPOUT_AT open="--open $BAR_AT" surfaces=bar,popout ;;
        *) fail "unknown cell $cell" ;;
    esac
    case $cell in *-busy) low=0.3 high=0.5 most=600 ;; esac
    ms=$(((30 + quiet) * 1000 + clicks * most))
    dir=$out/$cell
    mkdir "$dir" "$dir/run" "$dir/home"
    chmod 700 "$dir/run" "$dir/home"
    chown "$uid" "$dir/run" "$dir/home"
    switches=
    case $cell in *-*) switches=" ${cell#*-}" ;; esac
    { cat "$CLIENT_CONFIG"; echo "// hover-trial $surface$switches"; } >"$dir/client.kdl"
    sed "s|@wm@|$WM|;s|@client@|$CLIENT|;s|@config@|$dir/client.kdl|;s|@connector@|$CONNECTOR|;s|@mode@|$MODE|" \
        "$here/desktop.kdl" >"$dir/desktop.kdl"
    cp "$here/core.kdl" "$dir/core.kdl"
    log=$dir/console
    # A guest links this to its serial console.
    if [ -n "${CONSOLE:-}" ]; then ln -s "$CONSOLE" "$log"; fi

    scope "$base" 8192 4096 1 1
    scope "$base/owner" 4096 2048 1 1
    scope "$base/owner/session" 3072 1536 0 0
    scope "$base/owner/intake" 1024 512 0 1
    scope "$base/native" 3072 1536 1 0
    leaves "$base/native" 64 256
    scope "$base/shell" 1024 512 1 0
    leaves "$base/shell" 32 128

    echo "cell $cell: $((ms / 1000)) seconds"
    # shellcheck disable=SC2086
    PYTHONPATH=$PROBES python3 -B "$here/click.py" --isolated-session --vt "$VT" \
        --size "$(echo "${MODE%@*}" | tr x ,)" --at "$at" $open --clicks "$clicks" \
        --gap $low $high --quiet "$quiet" >>"$log" 2>&1 &
    clicker=$!
    sleep 2
    # shellcheck disable=SC2086
    (
        echo 0 >"$base/owner/session/cgroup.procs"
        ulimit -l 1310720
        exec setpriv --reuid "$uid" --regid "$(id -g "$RUN_AS")" --init-groups --no-new-privs \
            env HOME="$dir/home" XDG_RUNTIME_DIR="$dir/run" USER="$RUN_AS" LOGNAME="$RUN_AS" \
            SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE=1 \
            SOPHIA_NATIVE_CGROUP_ROOT="$base/native" SOPHIA_SHELL_CGROUP_ROOT="$base/shell" \
            SOPHIA_INTAKE_CGROUP_ROOT="$base/owner/intake" $EXTRA_ENV \
            "$PROGRAMS/sophia" session run --session-mode=normal --display=:94 --native-scanout \
            --frame-history=full --input-seat=seat0 --max-runtime-ms="$ms" \
            --config="$dir/core.kdl" --desktop-profile="$dir/desktop.kdl" \
            "--factotum-agent=$PROGRAMS/sophia-factotum" \
            "--factotum-pam-helper=$PROGRAMS/sophia-factotum-pam"
    ) >>"$log" 2>&1 </dev/null && result=0 || result=$?
    echo "session $cell exit=$result"
    kill "$clicker" 2>/dev/null || :
    wait "$clicker" || :
    clicker=
    drop
    # Give the VT back at once; the later cells would fail the same way.
    [ "$result" = 0 ] || fail "session $cell failed; see the end of $log"
    ran="$ran $cell"
    if [ -f "$log" ]; then
        python3 -B "$here/join.py" "$log" --surfaces "$surfaces" | tee "$dir/result" || :
    fi
done
