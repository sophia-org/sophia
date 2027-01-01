#!/bin/bash
# Keep a private copy outside the initramfs. Build before taking the KVM lock.
set -euo pipefail
[[ $# == 1 && -d $1 && $1 == /* && ! -e $1/xtask ]]
cd "$(dirname "$0")/../../../.."
build=(cargo)
if [[ ${SOPHIA_AGENT_KIT_SLOT-} == 1 ]]; then
    # The calling xtask holds this slot for the entire guest build and run.
    : "${CARGO_TARGET_DIR:?agent-kit requires a build directory}"
elif command -v cargo-slot >/dev/null 2>&1; then
    build=(cargo-slot sophia cargo)
fi
runner=$("${build[@]}" build --locked --offline -p xtask --bin xtask \
    --message-format=json-render-diagnostics | python3 -c '
import json, sys
[path] = [row["executable"] for row in map(json.loads, sys.stdin)
          if row.get("executable") and row["target"]["name"] == "xtask"]
print(path)')
install -m700 "$runner" "$1/xtask"
