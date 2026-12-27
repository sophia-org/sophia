#!/bin/sh
# Run from this directory. Supply the reference common/ directory.
set -eu
common=${1:?supply the directory that contains fill.c and fill.h}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Wpedantic -Werror \
    -I"$common" t466.c check.c "$common/fill.c" -o "$tmp/check"
"$tmp/check"
