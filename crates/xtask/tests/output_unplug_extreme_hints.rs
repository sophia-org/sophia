//! The output-unplug verdict with the generic kkpy7cni client
//! (tools/probes/extreme_hints.c) on logs built from the emitters' own
//! formats: the passing run, and each way its proof must be refused.

// The whole verifier is compiled in; this file drives one mode of it.
#[allow(dead_code)]
#[path = "../src"]
mod source {
    pub mod output_unplug;
}

use source::output_unplug::{Mode, verify};

const START: &str = "\
sophia_qemu_unplug schema=1 status=starting isolation=headless control=none host_drm=none host_vt=none gpu=virtio-gpu mode=one single_card=1
sophia_qemu_guest schema=1 status=booting gpu=virtio-gpu scenario=output-unplug
sophia_qemu_topology schema=1 status=observed requested_heads=2 connectors=2 connected=2
sophia_qemu_unplug schema=1 status=running mode=one wm=true client=extreme-hints
sophia_live_session_startup schema=2 status=ready elapsed_msec=900 surface=true visual_detail=true presented=true outputs_ready=2/2 recovery_attempts=0
";

const CLIENT: &str = "\
sophia_qemu_wm schema=1 status=chrome frame_width=4
sophia_qemu_extreme_hints schema=1 status=start x=137 y=91 width=400 height=300 hold_ms=30000
sophia_qemu_extreme_hints schema=1 status=hints_set flags=32 max_width=2147483647 max_height=2147483647
sophia_qemu_extreme_hints schema=1 status=mapped
sophia_qemu_extreme_hints schema=1 status=placed x=0 y=0 width=400 height=300 synthetic=0
sophia_qemu_extreme_hints schema=1 status=holding hold_ms=30000
sophia_qemu_unplug schema=1 status=extreme_hints_barrier client=holding
";

const LOSS: &str = "\
sophia_qemu_unplug schema=1 status=sending action=off target=Console_1
sophia_qemu_unplug schema=1 status=sent action=off target=Console_1
sophia_live_input_epoch schema=1 reason=output_topology transition=1 epoch=2 revoked_leases=0
sophia_live_output_topology schema=1 status=quiesced transition=1 outcome=drained abandoned_scanouts=0
sophia_live_output_topology schema=1 status=published transition=1 topology_epoch=2 generation=2 outputs=1 changed=true restored_images=1 policy_required=false input=quarantined
sophia_live_output_topology schema=1 status=settled transition=1 retirements=1 input=enabled
";

const COMPLETE: &str = "sophia_qemu_extreme_hints schema=1 status=complete\n";

const END: &str = "\
sophia_qemu_unplug schema=1 status=uevents drm_hotplug=1 input_remove=0 input_add=0
sophia_live_session schema=7 status=bounded_complete display=:181 elapsed_msec=40000
sophia_qemu_guest schema=1 status=complete scenario=output-unplug
sophia_qemu_unplug schema=1 status=guest_exited qemu_exit=0
";

fn log(start: &str, client: &str, loss: &str, complete: &str) -> String {
    format!("{start}{client}{loss}{complete}{END}")
}

fn passing() -> String {
    log(START, CLIENT, LOSS, COMPLETE)
}

#[test]
fn a_placed_window_with_the_extreme_maximum_held_through_the_removal_passes() {
    let summary = verify(&passing(), Mode::One).unwrap();
    assert!(
        summary.iter().any(|line| line
            == "sophia_qemu_output_unplug_verdict schema=1 status=extreme_hints_held max_width=2147483647 max_height=2147483647 placed_x=0 placed_y=0"),
        "{summary:?}"
    );
}

#[test]
fn a_placement_at_negative_coordinates_is_movement() {
    let client = CLIENT.replace("status=placed x=0 y=0 ", "status=placed x=-8 y=-30 ");
    let summary = verify(&log(START, &client, LOSS, COMPLETE), Mode::One).unwrap();
    assert!(
        summary
            .iter()
            .any(|line| line.ends_with("placed_x=-8 placed_y=-30")),
        "{summary:?}"
    );
}

#[test]
fn every_break_in_the_extreme_hints_proof_is_refused() {
    let geometry = "sophia_wm_geometry_failure schema=1 status=failed failure_code=chrome_coordinate_overflow operation=snapshot_constraints origin=surface surface=1 surface_generation=1 output=1 clearance=8 x=0 y=0 width=400 height=300 min_width=none min_height=none max_width=2147483647 max_height=2147483647\n";
    let cases = [
        (
            log(START, &format!("{CLIENT}{geometry}"), LOSS, COMPLETE),
            "geometry failure operation=snapshot_constraints failure_code=chrome_coordinate_overflow",
        ),
        (
            log(
                START,
                CLIENT,
                LOSS,
                "sophia_qemu_extreme_hints schema=1 status=failed stage=x_error detail=3\n",
            ),
            "contains a failure marker: sophia_qemu_extreme_hints",
        ),
        (
            log(START, &CLIENT.replace("x=0 y=0", "x=137 y=91"), LOSS, COMPLETE),
            "did not move the window off its start",
        ),
        (
            log(
                START,
                &CLIENT.replace("max_width=2147483647", "max_width=4096"),
                LOSS,
                COMPLETE,
            ),
            "read-back hints are not PMaxSize",
        ),
        (
            log(
                START,
                &CLIENT.replace(
                    "sophia_qemu_unplug schema=1 status=extreme_hints_barrier client=holding\n",
                    "",
                ),
                LOSS,
                COMPLETE,
            ),
            "no barrier",
        ),
        (
            log(
                START,
                &CLIENT.replace("sophia_qemu_extreme_hints schema=1 status=placed x=0 y=0 width=400 height=300 synthetic=0\n", ""),
                LOSS,
                COMPLETE,
            ),
            "no placed record",
        ),
        (
            log(
                START,
                &format!(
                    "{}sophia_qemu_extreme_hints schema=1 status=mapped\n",
                    CLIENT.replace("sophia_qemu_extreme_hints schema=1 status=mapped\n", "")
                ),
                LOSS,
                COMPLETE,
            ),
            "out of order",
        ),
        (
            log(START, &format!("{CLIENT}{COMPLETE}"), LOSS, ""),
            "did not hold through the last action",
        ),
        (
            log(&START.replace("wm=true", "wm=false"), CLIENT, LOSS, COMPLETE),
            "not run with the WM",
        ),
    ];
    let placed = "status=placed x=0 y=0 ";
    let malformed = [
        (
            CLIENT.replace(placed, "status=placed x=0 "),
            "placed record has no numeric y",
        ),
        (
            CLIENT.replace(placed, "status=placed y=0 "),
            "placed record has no numeric x",
        ),
        (
            CLIENT.replace(placed, "status=placed x=left y=0 "),
            "placed record has no numeric x",
        ),
        (
            CLIENT.replace(placed, "status=placed x=0 y=70000 "),
            "placed record has no numeric y",
        ),
        (
            CLIENT.replace("status=start x=137 y=91 ", "status=start x=137 "),
            "start record has no numeric y",
        ),
        // Both y absent once compared equal, which passed as movement.
        (
            CLIENT
                .replace("status=start x=137 y=91 ", "status=start x=0 ")
                .replace(placed, "status=placed x=0 "),
            "start record has no numeric y",
        ),
        (
            CLIENT.replace("flags=32 ", "flags=48 "),
            "read-back hints are not PMaxSize",
        ),
        (
            CLIENT.replace("flags=32 ", ""),
            "read-back hints are not PMaxSize",
        ),
        (
            CLIENT.replace("sophia_qemu_wm schema=1 status=chrome frame_width=4\n", ""),
            "committed no frame",
        ),
        (
            CLIENT.replace("frame_width=4", "frame_width=0"),
            "committed no frame",
        ),
        (
            format!(
                "{}sophia_qemu_wm schema=1 status=chrome frame_width=4\n",
                CLIENT.replace("sophia_qemu_wm schema=1 status=chrome frame_width=4\n", "")
            ),
            "frame after the barrier",
        ),
    ];
    let cases = cases.into_iter().chain(
        malformed
            .into_iter()
            .map(|(client, expected)| (log(START, &client, LOSS, COMPLETE), expected)),
    );
    for (changed, expected) in cases {
        let error = verify(&changed, Mode::One).unwrap_err();
        assert!(
            error.contains(expected),
            "expected {expected:?}, got {error:?}"
        );
    }
}
