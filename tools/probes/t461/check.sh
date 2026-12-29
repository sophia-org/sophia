#!/bin/sh
# A successful run reproduces observations, including two expected refusals.
set -eu
umask 077
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/queue" "$tmp/control"; rmdir "$tmp"' EXIT
cc -std=c11 -O2 -Wall -Wextra -Werror -Wpedantic mq.c -lrt -o "$tmp/queue"
uname -srmo
sha256sum mq.c "$tmp/queue"
timeout 20 "$tmp/queue" normal
for fault in prefix pixel; do
    rc=0
    timeout 20 "$tmp/queue" "bad-$fault" >"$tmp/control" || rc=$?
    test "$rc" -eq 3
    grep -Fx "rejected=$fault kept=1" "$tmp/control"
done
