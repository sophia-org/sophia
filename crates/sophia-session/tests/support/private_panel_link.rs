#![cfg(test)]
use super::*;

#[cfg(all(
    feature = "experimental-output-host",
    not(feature = "experimental-combined-frame-job"),
    target_os = "linux",
    target_arch = "x86_64"
))]
impl ShellComponentConnections {
    /// The transport itself, for the two-bar guest's copy hold and probe.
    pub(crate) fn guest_transport(
        &mut self,
        key: ComponentConnectionKey,
    ) -> &mut sophia_runtime::ShellComponentTransport {
        self.require_phase(key, ComponentConnectionPhase::Connected)
            .unwrap();
        &mut self.connections[key.slot].transport
    }
}

#[cfg(all(
    feature = "experimental-output-bindings",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[test]
fn independent_bar_turns_have_no_single_request_and_still_report_faults() {
    use crate::live_session::c_sdk_fixture_process::Scratch;
    let root = Scratch::new();
    let mut owner = ShellComponentConnections::new().unwrap();
    let slot = owner
        .add(
            "panel",
            ShellComponentRole::Bar,
            &root.0.join("panel"),
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
    owner.connections[slot].output_bar = Some(Default::default());
    let key = owner.reserve_attempt(slot).unwrap();
    let (grant, _, _) = owner.native_pull_plan(key).unwrap();
    let connection = &mut owner.connections[slot];
    let limits = connection.limits.as_ref().unwrap();
    assert_eq!(grant.capacity, 4 << 20);
    assert_eq!(limits.max_resource_bytes, 2 << 20);
    assert_eq!(grant.max_width as u32, limits.max_width_px);
    assert_eq!(grant.max_height as u32, limits.max_height_px);
    assert!(grant.max_width >= 5120 && 5120 * 24 * 4 <= limits.max_resource_bytes);
    connection.trial = Some(Trial::default());
    let now = Instant::now();
    for step in [
        Step::Progress,
        Step::Progress,
        Step::Waiting,
        Step::Complete,
        Step::Complete,
    ] {
        connection
            .observe_trial_step(key, now, Ok(Some(step)))
            .unwrap();
        assert!(connection.trial.as_ref().unwrap().request.is_none());
    }
    assert!(
        connection
            .observe_trial_step(key, now, Err(sophia_runtime::PanelStop::PeerClosed))
            .is_err()
    );
    assert_eq!(
        connection.trial.as_ref().unwrap().cause,
        Some("peer_closed")
    );
    owner.close(key).unwrap();
}

#[test]
fn bar_selection_cannot_survive_its_grant_or_reach_another_role() {
    let root = std::env::temp_dir().join(format!("trial-reservation-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut owner = ShellComponentConnections::new().unwrap();
    let uid = rustix::process::geteuid().as_raw();
    let bar = owner
        .add("panel", ShellComponentRole::Bar, &root.join("p"), uid)
        .unwrap();
    let neighbour = owner
        .add("dock", ShellComponentRole::Dock, &root.join("d"), uid)
        .unwrap();
    assert_eq!(owner.check_trial_profile(neighbour), Err("not_bar"));
    assert_eq!(owner.check_trial_profile(bar), Ok(()));
    let k = owner.reserve_attempt(bar).unwrap();
    let dock = owner.reserve_attempt(neighbour).unwrap();
    assert!(owner.connections[bar].trial.is_none());
    assert_eq!(
        owner.select_trial(dock),
        Err(ComponentConnectionError::InvalidSelection)
    );
    owner.select_trial(k).unwrap();
    assert_eq!(
        owner.select_trial(k),
        Err(ComponentConnectionError::InvalidSelection)
    );
    assert!(owner.connections[neighbour].trial.is_none());
    assert!(owner.connections[bar].images.is_none());
    assert!(!root.join("p/pixel-v1.sock").exists());
    owner.close(k).unwrap();
    let next = owner.reserve_attempt(bar).unwrap();
    assert_ne!(k.grant, next.grant);
    assert_eq!(
        owner.select_trial(k),
        Err(ComponentConnectionError::StaleAttempt)
    );
    assert!(owner.connections[bar].trial.is_none());
    assert!(owner.trial_cause(k).is_none());
    owner.close(next).unwrap();
    owner.close(dock).unwrap();
    drop(owner);
    std::fs::remove_dir(root).unwrap();
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
#[test]
fn pin_diagnostic_distinguishes_policy_from_a_syscall_refusal() {
    use sophia_runtime::private_transfer::Failure;
    let registration =
        |stage, errno| registration_detail(Err(Failure::Registration { stage, errno }));
    assert_eq!(
        registration("register_buffers", Some(12)),
        " pin_stage=register_buffers pin_errno=12"
    );
    assert_eq!(
        registration("policy_disabled", None),
        " pin_stage=policy_disabled pin_errno=none"
    );
    assert!(registration_detail(Ok(())).is_empty());
    assert!(registration_detail(Err(Failure::Budget)).is_empty());
}

#[test]
fn only_a_topology_pause_records_output_loss_before_revocation() {
    let root = std::env::temp_dir().join(format!("trial-pause-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut owner = ShellComponentConnections::new().unwrap();
    let uid = rustix::process::geteuid().as_raw();
    let bar = owner
        .add("panel", ShellComponentRole::Bar, &root.join("p"), uid)
        .unwrap();
    for (pause, earlier, expected) in [
        ("topology_rebuild", None, "outputs_changed"),
        ("seat_release", None, "attempt_ended"),
        ("native_unavailable", None, "attempt_ended"),
        (
            "topology_rebuild",
            Some(sophia_runtime::PanelStop::AllocationLost),
            "allocation_lost",
        ),
        (
            "seat_release",
            Some(sophia_runtime::PanelStop::OutputChange),
            "outputs_changed",
        ),
    ] {
        let key = owner.reserve_attempt(bar).unwrap();
        owner.select_trial(key).unwrap();
        if let Some(first) = earlier {
            let trial = owner.connections[bar].trial.as_mut().unwrap();
            assert_eq!(trial.observe_stop(first), expected);
            trial.observe_stop(sophia_runtime::PanelStop::PeerClosed);
        }
        owner.note_trial_pause(key, pause);
        owner.close(key).unwrap();
        owner.note_trial_pause(key, "topology_rebuild");
        owner.close(key).unwrap();
        assert_eq!(owner.trial_cause(key).unwrap_or("attempt_ended"), expected);
        let next = owner.reserve_attempt(bar).unwrap();
        assert_ne!(key.grant, next.grant);
        owner.note_trial_pause(key, "topology_rebuild");
        assert_eq!(owner.trial_cause(key).unwrap_or("attempt_ended"), expected);
        assert_eq!(owner.trial_cause(next), None);
        owner.close(next).unwrap();
    }
    drop(owner);
    std::fs::remove_dir(root).unwrap();
}

#[cfg(feature = "experimental-panel-default")]
#[test]
fn panel_default_lean_permissions_stay_with_the_fresh_recovery() {
    let root = std::env::temp_dir().join(format!("panel-profile-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut owner = ShellComponentConnections::new().unwrap();
    let bar = owner
        .add(
            "panel",
            ShellComponentRole::Bar,
            &root.join("p"),
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
    owner.enable_lean_frame_transactions().unwrap();
    let first = owner.reserve_attempt(bar).unwrap();
    owner.select_trial(first).unwrap();
    assert!(owner.connections[bar].trial.is_some());
    assert!(owner.connections[bar].images.is_none());
    owner.close(first).unwrap();
    let next = owner.reserve_attempt(bar).unwrap();
    assert_ne!(next.grant, first.grant);
    assert!(owner.connections[bar].trial.is_none());
    assert!(owner.frame_transactions && owner.frame_lean && owner.frame_terminal_only);
    assert_eq!(
        owner.select_trial(first),
        Err(ComponentConnectionError::StaleAttempt)
    );
    owner.close(next).unwrap();
    drop(owner);
    std::fs::remove_dir(root).unwrap();
}

#[cfg(all(target_os = "linux", feature = "experimental-panel-default"))]
#[path = "private_panel_wire.rs"]
mod wire;

#[cfg(target_os = "linux")]
#[path = "private_panel_progress.rs"]
pub(crate) mod progress;
