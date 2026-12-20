#!/bin/sh
# Run with cargo-slot sophia tools/check_native_components.sh.
set -eu
cd "$(dirname "$0")/.."

cargo test --locked --offline --all-features \
    -p sophia-config --test shell_components \
    -p sophia-engine --test shell_work_area \
    -p sophia-runtime --test shell_file_descriptor_c --test shell_files_c_roles

# Each pass creates new connections. Cargo accepts a filter matching zero tests.
log=$(mktemp)
trap 'rm -f "$log"' EXIT
set -- reconnect_tests::coordination:: reconnect_tests::edge:: \
    reconnect_tests::gpu:: reconnect_tests::lock:: reconnect_tests::wire:: \
    reconnect_tests::bundled_probe:: \
    two_role_panel_reconnect_progresses_after_all_old_native_work_completes \
    fully_connected_three_role_replacement_keeps_neighbors_and_exact_completion \
    revision_13_reconnect_recovers_every_credit_after_saturated_growth \
    reconnect_tests::reservations:: reconnect_tests::scale:: reconnect_tests::budget:: \
    shell_component_connections::tests:: shell_component_processes::authentication::tests::sdk:: \
    native_text::
for pass in 1 2 3; do
    echo "Native component pass $pass"
    if ! cargo test --locked --offline --all-features -p sophia-session --lib -- "$@" >"$log"; then
        cat "$log"
        exit 1
    fi
    cat "$log"
    for group in "$@"; do
        grep -q "^test .*$group.* \.\.\. ok$" "$log" || {
            echo "No passing test for $group" >&2
            exit 1
        }
    done
done
