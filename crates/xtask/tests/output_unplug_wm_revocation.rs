//! The output-unplug verdict on the authenticated generic WM's revocation
//! record: Session revokes its wire when it ends, so the record passes only
//! after Session began to stop and after the WM projected.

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
sophia_qemu_unplug schema=1 status=running mode=one wm=true client=none
sophia_live_session_startup schema=2 status=ready elapsed_msec=900 surface=true visual_detail=true presented=true outputs_ready=2/2 recovery_attempts=0
";

const LOSS: &str = "\
sophia_qemu_unplug schema=1 status=sending action=off target=Console_1
sophia_qemu_unplug schema=1 status=sent action=off target=Console_1
sophia_live_input_epoch schema=1 reason=output_topology transition=1 epoch=2 revoked_leases=0
sophia_live_output_topology schema=1 status=quiesced transition=1 outcome=drained abandoned_scanouts=0
sophia_live_output_topology schema=1 status=published transition=1 topology_epoch=2 generation=2 outputs=1 changed=true restored_images=1 policy_required=false input=quarantined
sophia_live_output_topology schema=1 status=settled transition=1 retirements=1 input=enabled
sophia_qemu_unplug schema=1 status=uevents drm_hotplug=1 input_remove=0 input_add=0
";

const STOPPING: &str = "sophia_live_session_quiescence schema=3 status=started reason=runtime_deadline timeout_msec=2000\n";

const END: &str = "\
sophia_live_session schema=7 status=bounded_complete display=:181 elapsed_msec=40000
sophia_qemu_guest schema=1 status=complete scenario=output-unplug
sophia_qemu_unplug schema=1 status=guest_exited qemu_exit=0
";

fn revoked(projections: &str) -> String {
    format!(
        "sophia_qemu_wm schema=1 status=revoked generation=1 cycles=7 projections={projections} rejected=0\n"
    )
}

#[test]
fn a_revocation_after_the_session_began_to_stop_passes() {
    for log in [
        format!("{START}{LOSS}{STOPPING}{END}"),
        format!("{START}{LOSS}{STOPPING}{}{END}", revoked("7")),
        format!("{START}{LOSS}{STOPPING}{END}{}", revoked("7")),
    ] {
        verify(&log, Mode::One).unwrap();
    }
}

#[test]
fn an_early_or_unprojected_revocation_is_refused() {
    for log in [
        format!("{START}{}{LOSS}{STOPPING}{END}", revoked("7")),
        format!("{START}{LOSS}{}{STOPPING}{END}", revoked("7")),
        format!("{START}{LOSS}{}{END}", revoked("7")),
        format!("{START}{LOSS}{STOPPING}{}{END}", revoked("0")),
        format!("{START}{LOSS}{STOPPING}{}{END}", revoked("many")),
    ] {
        let error = verify(&log, Mode::One).unwrap_err();
        assert!(error.contains("the WM was revoked"), "{error}");
    }
}
