#!/bin/sh
# Link the Runtime library without pulling in platform-specific dev dependencies.
set -eu
umask 077
out=
target=
if [ "$#" -ne 0 ]; then
    if [ "$1" != --build-only ] || { [ "$#" -ne 2 ] && [ "$#" -ne 4 ]; }; then
        echo "usage: $0 [--build-only FILE [TARGET LINKER]]" >&2
        exit 2
    fi
    case "$2" in
        /*) out=$2 ;;
        *) out=$PWD/$2 ;;
    esac
    if [ "$#" -eq 4 ]; then
        target=$3
        linker=$4
        test -n "$target" && test -n "$linker" || exit 2
    fi
fi
cd "$(dirname "$0")/../../.."
tmp=$(mktemp -d)
trap 'rm -f "$tmp/build" "$tmp/check" "$tmp/results"; rmdir "$tmp"' EXIT
set -- cargo build --locked --offline --lib -p sophia-runtime --features test-support --message-format=json-render-diagnostics
if [ -n "$target" ]; then
    set -- "$@" --target "$target"
fi
if command -v cargo-slot >/dev/null 2>&1; then
    set -- cargo-slot sophia "$@"
fi
"$@" >"$tmp/build"
artifact() {
    python3 -c '
import json,sys
[lib] = [name for r in map(json.loads,sys.stdin)
         if r.get("target",{}).get("name")==sys.argv[1]
         for name in r["filenames"] if name.endswith(".rlib")]
print(lib)' "$1" <"$tmp/build"
}
runtime=$(artifact sophia_runtime)
protocol=$(artifact sophia_protocol)
core=$(artifact sophia_9p)
set -- rustc
if [ -n "$target" ]; then
    # Cross builds put host proc macros outside the target directory.
    set -- "$@" --target "$target" -C "linker=$linker" \
        -L "dependency=$(dirname "$runtime")/../../debug/deps"
fi
"$@" --edition=2024 -D warnings --test tools/probes/t461/portable.rs \
    -L dependency="$(dirname "$runtime")/deps" --extern "sophia_runtime=$runtime" --extern "sophia_protocol=$protocol" \
    --extern "sophia_9p=$core" -o "$tmp/check"
if [ -n "$out" ]; then
    # Use a new output path. Never overwrite a previous receipt's executable.
    (set -C; cat "$tmp/check" >"$out")
    chmod 700 "$out"
    exit 0
fi
if ! "$tmp/check" >"$tmp/results"; then
    cat "$tmp/results" >&2
    exit 1
fi
cat "$tmp/results"
grep -q '^test result: ok\. 34 passed; 0 failed; 0 ignored;' "$tmp/results"
