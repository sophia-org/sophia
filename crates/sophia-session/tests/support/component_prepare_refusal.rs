//! What a direct-grant refusal does to a component selection, at prepare.
//!
//! A component declaring `gpu "direct"` used to be started, negotiated and
//! failed in service at every backoff interval for ever when the grant could
//! not be constituted, because the only decision made at prepare was
//! all-or-nothing and session-fatal. These pin the replacement: the refusal is
//! decided once, names every component it refuses, and leaves the components
//! that asked for no grant alone.

use super::super::component_lifecycle::{admitted_without_direct, refusal_records};
use sophia_config::{ShellComponentConfig, ShellComponentRole, ShellGpuMode};

fn component(id: &str, role: ShellComponentRole, gpu: ShellGpuMode) -> ShellComponentConfig {
    ShellComponentConfig {
        id: id.into(),
        role,
        executable: std::path::PathBuf::from("/usr/bin/component"),
        config: None,
        gpu,
        reservation: None,
        transport: Default::default(),
        services: Vec::new(),
        service_actions: Vec::new(),
        pointer: Default::default(),
        each_output: false,
        preferred_output: None,
    }
}

/// The three refusals the coordinator raises, each of which now reaches a
/// record rather than failing session start.
const REFUSALS: [&str; 3] = [
    "the active render device is unavailable",
    "the active render device is absent from the admitted inventory",
    "the admitted inventory contains an ambiguous active render device",
];

#[test]
fn every_coordinator_refusal_names_the_grant_rather_than_going_unclassified() {
    // `other` is a gap in the cause table, not a kind of failure. The
    // ambiguous case is the dual-GPU host the investigation opened on.
    for refusal in REFUSALS {
        let selected = [component(
            "bar",
            ShellComponentRole::Bar,
            ShellGpuMode::Direct,
        )];
        let records = refusal_records(&selected, refusal);
        assert_eq!(records.len(), 1, "{refusal}");
        assert!(
            records[0].contains("cause=gpu_grant"),
            "{refusal} classified as something else: {}",
            records[0]
        );
    }
}

#[test]
fn a_refusal_names_every_direct_component_and_no_denied_one() {
    let selected = [
        component("bar", ShellComponentRole::Bar, ShellGpuMode::Direct),
        component(
            "launcher",
            ShellComponentRole::ApplicationLauncher,
            ShellGpuMode::Denied,
        ),
        component("dock", ShellComponentRole::Dock, ShellGpuMode::Direct),
    ];
    let records = refusal_records(&selected, REFUSALS[2]);
    assert_eq!(records, vec![
        "sophia_shell_component schema=1 status=start_refused cause=gpu_grant slot=0 role=bar gpu_mode=direct".to_string(),
        "sophia_shell_component schema=1 status=start_refused cause=gpu_grant slot=2 role=dock gpu_mode=direct".to_string(),
    ]);

    // The denied launcher keeps the CPU rasterize path, which needs no
    // device, and the slots reported above are its neighbours' declared
    // positions rather than the runtime slots nobody now occupies.
    let admitted = admitted_without_direct(&selected);
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0].id, "launcher");
}

#[test]
fn a_selection_that_asked_for_no_grant_is_refused_nothing() {
    let selected = [
        component("bar", ShellComponentRole::Bar, ShellGpuMode::Denied),
        component("dock", ShellComponentRole::Dock, ShellGpuMode::Denied),
    ];
    assert!(refusal_records(&selected, REFUSALS[0]).is_empty());
    assert_eq!(admitted_without_direct(&selected).len(), 2);
}

#[test]
fn a_selection_of_only_direct_components_keeps_nothing() {
    // Prepare returns no component session here rather than an error: a
    // component that cannot get a device is not a reason to withhold the
    // desktop.
    let selected = [
        component("bar", ShellComponentRole::Bar, ShellGpuMode::Direct),
        component("dock", ShellComponentRole::Dock, ShellGpuMode::Direct),
    ];
    assert_eq!(refusal_records(&selected, REFUSALS[1]).len(), 2);
    assert!(admitted_without_direct(&selected).is_empty());
}

#[test]
fn a_refused_record_survives_evidence_reduction_whole() {
    // The record is useless if reduction drops it, and a status the allowlist
    // does not admit is dropped silently -- which is the original defect in
    // miniature. Assert through the reducer, not against the format string.
    let selected = [component(
        "bar",
        ShellComponentRole::Bar,
        ShellGpuMode::Direct,
    )];
    let record = refusal_records(&selected, REFUSALS[2]).remove(0);
    assert_eq!(
        crate::diagnostics::reduced_record(&record).unwrap(),
        record,
        "reduction dropped a field the refusal needs"
    );
}

#[test]
fn a_supplied_each_output_bar_cannot_take_the_single_source_launch_path() {
    use crate::live_session::metadata_shell::component_launch::ShellComponentLaunch;

    let mut bar = component("bar", ShellComponentRole::Bar, ShellGpuMode::Denied);
    assert!(ShellComponentLaunch::new(bar.clone(), Some(24), None).is_ok());
    bar.each_output = true;
    let error = ShellComponentLaunch::new(bar, Some(24), None)
        .err()
        .expect("a standalone launch has no owner for a second source");
    assert!(error.to_string().contains(r#"outputs "each""#));
}

#[test]
fn only_the_funded_host_accepts_an_explicit_cpu_bar_without_a_connector() {
    use crate::live_session::metadata_shell::component_launch::validate_output_profile;
    let mut bar = component("bar", ShellComponentRole::Bar, ShellGpuMode::Denied);
    let menu = component(
        "menu",
        ShellComponentRole::ApplicationLauncher,
        ShellGpuMode::Denied,
    );
    assert!(validate_output_profile(&[bar.clone()], true, true).is_ok());
    bar.each_output = true;
    let enabled = cfg!(all(
        feature = "experimental-output-host",
        target_os = "linux",
        target_arch = "x86_64"
    ));
    assert_eq!(
        validate_output_profile(&[bar.clone(), menu], true, false).is_ok(),
        enabled
    );
    assert!(validate_output_profile(&[bar.clone()], true, true).is_err());
    assert!(validate_output_profile(&[bar.clone()], false, false).is_err());
    bar.preferred_output = Some("DP-1".into());
    assert!(validate_output_profile(&[bar.clone()], true, false).is_err());
    bar.preferred_output = None;
    bar.gpu = ShellGpuMode::Direct;
    assert!(validate_output_profile(&[bar.clone()], true, false).is_err());
    bar.gpu = ShellGpuMode::Denied;
    bar.role = ShellComponentRole::ApplicationLauncher;
    assert!(validate_output_profile(&[bar], true, false).is_err());
}
