#!/usr/bin/env bash
set -euo pipefail
mode=${1:-check}
case "$mode" in
  session|session-guest|session-frames|session-frames-guest|session-replay)
    cargo build --offline --locked --release -p sophia-session --no-default-features \
        --features darwin-headless --bin sophia-darwin-session
    binary="$CARGO_TARGET_DIR/release/sophia-darwin-session"
    shasum -a 256 "$binary" >&2
    if [[ $mode == session-frames-guest ]]; then
        exec python3 tools/darwin/puredarwin.py "$binary" --frames
    fi
    if [[ $mode == session-replay ]]; then
        ui="$CARGO_TARGET_DIR/release/Scene"
        xcrun --sdk macosx swiftc -parse-as-library -warnings-as-errors \
            tools/darwin/Frame.swift tools/darwin/Scene.swift -o "$ui"
        "$binary" --frames-bgra | "$ui" --snapshots
        exit 0
    fi
    if [[ $mode == session-frames ]]; then
        adapter="$CARGO_TARGET_DIR/release/FrameCheck"
        xcrun --sdk macosx swiftc -parse-as-library -warnings-as-errors \
            tools/darwin/Frame.swift tools/darwin/FrameCheck.swift -o "$adapter"
        "$binary" --frames-bgra | "$adapter"
        exit 0
    fi
    if [[ $mode == session-guest ]]; then
        exec python3 tools/darwin/puredarwin.py "$binary" --session
    fi
    exec "$binary" "${@:2}"
    ;;
  probe) exec python3 tools/darwin/puredarwin.py --probe ;;
  check|check-headless)
    cargo test --locked -p sophia-wake -p sophia-linux-peer -p sophia-sysv-shm
    cargo clippy --locked --all-targets -p sophia-wake -p sophia-linux-peer -p sophia-sysv-shm -- -D warnings
    cargo test --locked -p sophia-protocol
    cargo test --locked -p sophia-9p --test version_and_framing --test fids_and_walks \
        --test unix_driver --test unix_readiness --test unix_readiness_allocations \
        --test waiting_and_bounds --test directories --test journal --test authentication \
        --test buffered_reads --test guarded_delivery --test journal_read_cost \
        -p sophia-engine --test admission_extent --test cursor -p sophia-renderer-live --lib
    cargo clippy --locked -p sophia-engine -p sophia-9p -p sophia-renderer-live --lib -- -D warnings
    cargo clippy --locked -p sophia-renderer-live --example portable_scene -- -D warnings
    if [[ $mode == check-headless ]]; then
        exit 0
    fi
    ;;
  window|guest|bench) ;;
  *) echo 'usage: tools/darwin/run check | check-headless | probe | session [--check | --iterations N | --frames] | session-guest | session-frames | session-frames-guest | session-replay | window | guest | bench [seconds [p95_limit_us]]' >&2; exit 2 ;;
esac
cargo build --locked --release -p sophia-renderer-live --example portable_scene
scene="$CARGO_TARGET_DIR/release/examples/portable_scene"
case "$mode" in
  guest) exec python3 tools/darwin/puredarwin.py "$scene" ;;
  bench)
    git rev-parse HEAD >&2
    shasum -a 256 "$scene" >&2
    exec /usr/bin/time -lp "$scene" "${2:-10}" "${@:3}"
    ;;
  check|window)
    ui="$CARGO_TARGET_DIR/release/Scene"
    xcrun --sdk macosx swiftc -parse-as-library -warnings-as-errors tools/darwin/Frame.swift tools/darwin/Scene.swift -o "$ui"
    if [[ $mode == check ]]; then
        "$scene" 1
        exec "$ui" "$scene" --check
    fi
    exec "$ui" "$scene"
    ;;
esac
