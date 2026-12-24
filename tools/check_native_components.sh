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
    reconnect_tests::bundled_probe:: reconnect_tests::idle_neighbor:: \
    reconnect_tests::round_budget:: \
    two_role_panel_reconnect_progresses_after_all_old_native_work_completes \
    fully_connected_three_role_replacement_keeps_neighbors_and_exact_completion \
    revision_13_reconnect_recovers_every_credit_after_saturated_growth \
    reconnect_tests::reservations:: reconnect_tests::scale:: reconnect_tests::budget:: \
    shell_component_connections::tests:: shell_component_processes::authentication::tests::sdk:: \
    a_frozen_then_killed_launcher_leaves_the_protected_bar_in_service round_bytes:: \
    file_negotiation::bounded_negotiation_visits_both_peers_and_alternates_first_owner \
    raw_files::stalled_launcher_preserves_openings_while_bar_reads_its_own_limits \
    raw_files::a_neighbor_or_retired_launcher_cannot_ack_the_current_opening \
    retained_launcher_bytes_tighten_replacement_while_bar_uploads \
    combined_wait_keeps_components_independent_across_replacement \
    joined_session_retains_failed_attempt_until_reap_and_exact_cleanup \
    component_scheduler_skips_unready_role_and_bounds_retries \
    native_text::
for pass in 1 2 3; do
    echo "Native component pass $pass"
    if ! cargo test --locked --offline --all-features -p sophia-session --lib \
        --test shell_component_connections_files --test shell_component_processes -- "$@" >"$log"; then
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
