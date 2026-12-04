#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo "usage: cargo-slot sophia tools/build_session_pgo.sh control | generate RAW_DIRECTORY | use MERGED_PROFILE" >&2
    exit 2
}

case "${1:-}" in
    control) [[ $# == 1 ]] || usage ;;
    generate) [[ $# == 2 && -d $2 ]] || usage ;;
    use) [[ $# == 2 && -f $2 && -s $2 ]] || usage ;;
    *) usage ;;
esac
: "${CARGO_TARGET_DIR:?run inside cargo-slot sophia}"
export SOPHIA_PGO_MODE=$1
if [[ $1 != control ]]; then
    SOPHIA_PGO_PATH=$(realpath -- "$2")
    export SOPHIA_PGO_PATH
fi
cd "$(dirname "$0")/.."
export RUSTC_WORKSPACE_WRAPPER="$PWD/tools/session_pgo_rustc.sh"

# Cargo fingerprints the wrapper path, but cannot see a change of mode or profile contents.
# Refresh just the instrumented inputs, keeping the same crate identities for every arm.
export SOPHIA_PGO_CRATES="sophia sophia_9p sophia_backend_live sophia_engine sophia_runtime sophia_session"
for crate in $SOPHIA_PGO_CRATES; do
    if [[ $crate == sophia ]]; then
        root=crates/sophia-cli/src/main.rs
    else
        root=crates/${crate//_/-}/src/lib.rs
    fi
    test -f "$root"
    touch -c "$root"
done
build=(cargo build --release --locked --offline -p sophia-cli --features native-session)
if [[ $SOPHIA_PGO_MODE == use ]]; then
    # LLVM can discard function counts and still return a successful build.
    "${build[@]}" 2>&1 | awk '
        { print; fflush() }
        /no profile data available for function|function control flow change detected \(hash mismatch\)/ { stale = 1 }
        END { if (stale) { print "Session PGO build refused: retrain on this source and toolchain"; exit 1 } }
    ' >&2
else
    "${build[@]}"
fi
sha256sum "$CARGO_TARGET_DIR/release/sophia"
