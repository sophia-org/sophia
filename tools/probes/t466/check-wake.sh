#!/bin/sh
# Run from this directory on Linux. Keep both arms on the same queue.
set -eu
common=${1:?supply the directory that contains fill.c and fill.h}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Wpedantic -Werror -DT466_WAKE_CHECK \
    -I"$common" t466.c check.c "$common/fill.c" -o "$tmp/check"
for policy in every coalesce; do
    timeout 60 "$tmp/check" "$policy" >"$tmp/$policy"
done
cmp "$tmp/every" "$tmp/coalesce"
cat "$tmp/every"
# The very first fill has no successor until the child answers it.
status=0
timeout 10 "$tmp/check" lose-first >"$tmp/out" 2>"$tmp/error" || status=$?
test "$status" = 1
grep -Fxq 'queued record without wake' "$tmp/error"
echo 't466: both wake policies agreed, missing first wake detected'
