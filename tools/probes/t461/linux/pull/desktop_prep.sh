#!/bin/sh
set -eu
[ "$(cat /proc/1/comm)" = init ]
grep -q sophia.t461=disposable /proc/cmdline
export PATH=/usr/bin:/bin
mkdir -p /tmp/.X11-unix /tmp/xdg /tmp/home /dev/pts /run/udev /dev/shm
mount -t devpts devpts /dev/pts
chmod 700 /tmp/home /tmp/xdg
chmod 1777 /tmp/.X11-unix /dev/shm
chown 1000:1000 /tmp/home /tmp/xdg
udevd --daemon
udevadm control --log-priority=err
for file in /modules/*.ko; do insmod "$file"; done
udevadm trigger --action=add
udevadm settle --timeout=6
chown 1000:1000 /dev/dri/card0 /dev/input/event* /dev/tty0
read -r mode < /target
target=${mode#boot-}
if [ "$mode" = focus ]; then target=session; fi
case "$target" in session|intake) ;; *) exit 1;; esac
(
    cd /sys/fs/cgroup/sophia-pull/u1000
    for group in . owner owner/session owner/intake native native/p64 shell shell/p32 app; do
        echo "desktop limits group=$group memory=$(cat $group/memory.max) swap=$(cat $group/memory.swap.max) tasks=$(cat $group/pids.max)"
    done
)
if [ "$mode" != "${mode#boot-}" ]; then
    echo "desktop pressure boot applied $target"
    high=1048576
    if [ "$target" = session ]; then high=67108864; fi
    echo "$high" > "/sys/fs/cgroup/sophia-pull/u1000/owner/$target/memory.high"
fi
echo 'desktop devices ready'
(
    cd /sys/fs/cgroup/sophia-pull/u1000
    snapshot() {
        at=$1
        group=$2
        events=
        while read -r key value; do
            events="$events $key=$value"
        done < "$group/memory.events.local"
        read -r bytes < "$group/memory.current"
        read -r swap < "$group/memory.swap.current"
        read -r limit < "$group/memory.high"
        read -r peak < "$group/pids.peak"
        read -r now rest < /proc/uptime
        echo "desktop tick=$at t=$now group=$group limit=$limit bytes=$bytes swap=$swap peak=$peak$events"
    }
    # Guest-only. Keep descriptor numbers private. The final argument is capacity.
    intake_shape() {
        IFS= read -r statline <"/proc/$pid/stat"
        # Fields after the last ')' start at 3. Field 22 is starttime.
        set -- ${statline##*) }
        start=${20}
        argc=0
        capacity=
        while IFS= read -r -d '' arg; do
            if [ "$argc" = 0 ]; then
                [ "$arg" = "$exe" ] || exit 1
            else
                case "$arg" in ''|*[!0-9]*) exit 1;; esac
                capacity=$arg
            fi
            argc=$((argc+1))
        done <"/proc/$pid/cmdline"
        echo "desktop intake pid=$pid start=$start argc=$argc capacity=$capacity"
    }
    census() {
        echo "desktop sample=$1"
        for scope in owner/session owner/intake app native/p[1234] shell/p[12]; do
            while read -r pid; do
                exe=$(readlink "/proc/$pid/exe" || true)
                echo "desktop member=$scope pid=$pid exe=$exe"
                case "$scope:$exe" in owner/intake:*/bin/sophia-intake) intake_shape;; esac
            done <"$scope/cgroup.procs"
            snapshot "$1" "$scope"
        done
    }
    challenge() {
        phase=$1
        census "$phase-before"
        echo "desktop pressure $phase applied $target"
        echo 4096 > "owner/$target/memory.high"
        sleep 4
        census "$phase-held"
        sleep 1
        echo "desktop pressure $phase lifted"
        echo max > "owner/$target/memory.high"
        for tick in 1 2 3 4 5 6; do
            sleep 0.25
            snapshot "$phase-$tick" owner/session
            snapshot "$phase-$tick" owner/intake
        done
        census "$phase-ready"
    }
    if [ "$mode" != "${mode#boot-}" ]; then
        # Only the test driver can acknowledge both pressure diagnostics.
        if ! read -r -t 20 reply </dev/ttyS0 || [ "$reply" != observed ]; then
            echo "desktop boot handshake failed"
            exit 1
        fi
        echo "desktop boot handshake observed"
        sleep 5
        census boot-held
        for leaf in shell/p1 shell/p2; do
            read -r tasks < "$leaf/pids.peak"
            [ "$tasks" = 0 ] || exit 1
        done
        echo "desktop pressure boot lifted"
        echo max > "owner/$target/memory.high"
        if [ -f /ballast ]; then
            read -r pid < /ballast
            kill -CONT "$pid"
        fi
        sleep 3
        census boot-recovered
    fi
    sleep 3
    challenge cold
    sleep 10
    challenge warm
    sleep 8
    census final
    if [ "$mode" = focus ]; then
        echo "desktop refocus first"
        sleep 9
        census refocused
    fi
) >/dev/console 2>&1 &
