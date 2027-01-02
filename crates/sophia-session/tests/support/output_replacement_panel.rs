#![cfg(test)]
use super::super::tests::{probe, profile};
use super::*;

fn screens() -> [LiveNativeOutputProbe; 2] {
    // Do not infer a connector's interface from its name.
    let mut panel = probe("pci-0000:05:00.0/internal");
    panel.built_in = true;
    panel.preferred_mode = Some(LibdrmNativeOutputTiming::new(1920, 1200, 60_000));
    panel.modes = vec![panel.preferred_mode.unwrap()];
    [panel, probe("usb-1/DVI-I-1")]
}

fn automatic() -> DesktopOutputCandidate {
    let mut candidate = profile();
    candidate.enable_unnamed = true;
    candidate.fallback_policy_key = None;
    candidate
}

fn choose(
    probes: &[LiveNativeOutputProbe],
    profile: &DesktopOutputCandidate,
    prior: Option<&DesktopOutputReconciliation>,
    external: bool,
    recovery: OutputRecovery,
) -> DesktopOutputReconciliation {
    let usual = resolve_probe_policy(probes, profile, prior).unwrap();
    let mut panel = LaptopPanel {
        closed: external,
        ..LaptopPanel::default()
    };
    let result = panel.select(usual, probes, profile, prior, recovery);
    let DesktopOutputResolution::Active(outputs) = result else {
        panic!("lost all screens")
    };
    outputs
}

#[test]
fn the_dock_uses_its_own_mode_and_focus_then_the_panel_returns() {
    let screens = screens();
    let profile = automatic();
    let mut pair = choose(&screens, &profile, None, false, OutputRecovery::Desired);
    assert_eq!(resolved_requests(&screens, &pair).unwrap().len(), 2);
    pair.focused_connector = Some(screens[0].connector.clone());
    let dock = choose(
        &screens,
        &profile,
        Some(&pair),
        true,
        OutputRecovery::Desired,
    );
    let requests = resolved_requests(&screens, &dock).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].connector, screens[1].connector);
    assert_eq!(requests[0].mode, screens[1].modes[0]);
    assert_eq!(dock.focused_connector.as_ref(), Some(&screens[1].connector));
    assert!(requests[0].mirror_of.is_none());
    assert_eq!(
        dock.outputs.iter().find(|o| o.enabled).unwrap().position,
        (0, 0)
    );
    let reopened = choose(
        &screens,
        &profile,
        Some(&dock),
        false,
        OutputRecovery::Desired,
    );
    assert_eq!(resolved_requests(&screens, &reopened).unwrap().len(), 2);
    let unplugged = choose(
        &screens[..1],
        &profile,
        Some(&dock),
        true,
        OutputRecovery::Desired,
    );
    let panel = resolved_requests(&screens, &unplugged).unwrap();
    assert_eq!(panel.len(), 1);
    assert_eq!(panel[0].connector, screens[0].connector);
    assert_eq!(panel[0].mode, screens[0].modes[0]);
    let returned = choose(
        &screens,
        &profile,
        Some(&unplugged),
        true,
        OutputRecovery::Desired,
    );
    assert_eq!(
        resolved_requests(&screens, &returned).unwrap()[0].connector,
        screens[1].connector
    );
}

#[test]
fn a_missing_or_unusable_external_never_leaves_the_panel_dark() {
    let profile = automatic();
    for i in 0..3 {
        let mut screens = screens();
        match i {
            0 => screens[1].connected = false,
            1 => screens[1].usable = false,
            _ => screens[1].modes.clear(),
        }
        let result = choose(&screens, &profile, None, true, OutputRecovery::Desired);
        let requests = resolved_requests(&screens, &result).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].connector, screens[0].connector);
    }
}

#[test]
fn hardware_recovery_can_use_the_panel_even_when_the_external_had_focus() {
    let screens = screens();
    let profile = automatic();
    let mut dock = choose(&screens, &profile, None, true, OutputRecovery::Desired);
    dock.focused_connector = Some(screens[1].connector.clone());
    let reduced = choose(
        &screens,
        &profile,
        Some(&dock),
        true,
        OutputRecovery::Conservative,
    );
    let fallback =
        super::super::recovery::conservative_realization(&screens, &profile, reduced).unwrap();
    let requests = resolved_requests(&screens, &fallback).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].connector, screens[0].connector);
}

#[test]
fn strict_profiles_do_not_take_a_dock_preference() {
    let screens = screens();
    let mut profile = automatic();
    profile.enable_unnamed = false;
    profile.inherit_sophia = true;
    profile.availability = sophia_config::DesktopOutputAvailability::Strict;
    let initial = choose(&screens, &profile, None, false, OutputRecovery::Desired);
    assert_eq!(
        initial,
        choose(&screens, &profile, None, true, OutputRecovery::Desired)
    );
}

#[test]
fn an_initially_closed_lid_and_later_changes_use_the_latest_inventory() {
    let probes = screens();
    let profile = automatic();
    let mut panel = LaptopPanel::default();
    let resolve = |panel: &mut LaptopPanel, heads| {
        let ordinary = resolve_probe_policy(heads, &profile, None).unwrap();
        let DesktopOutputResolution::Active(state) =
            panel.select(ordinary, heads, &profile, None, OutputRecovery::Desired)
        else {
            panic!()
        };
        resolved_requests(heads, &state)
            .unwrap()
            .into_iter()
            .map(|request| request.connector)
            .collect::<Vec<_>>()
    };
    // A lid change without a dock is remembered without interrupting the session.
    assert_eq!(
        resolve(&mut panel, &probes[..1]),
        [probes[0].connector.clone()]
    );
    assert!(!panel.observe(true));
    assert_eq!(resolve(&mut panel, &probes), [probes[1].connector.clone()]);
    assert!(!panel.observe(true));
    assert!(panel.observe(false));
    assert!(!panel.observe(false));
    assert_eq!(resolve(&mut panel, &probes).len(), 2);
    assert!(panel.observe(true));
    assert_eq!(
        resolve(&mut panel, &probes[1..]),
        [probes[1].connector.clone()]
    );
    assert!(!panel.observe(false));
}

#[test]
fn a_closed_lid_does_not_readmit_an_external_waiting_for_its_last_picture() {
    let probes = screens();
    let profile = automatic();
    let mut silent = SilentMonitors::default();
    silent.hold_aside(std::iter::once(probes[1].connector.as_str()));
    let resolved = resolve_probe_policy(&probes, &profile, None).unwrap();
    let available = silent.leave_out(resolved, &probes, &profile, None).unwrap();
    let mut panel = LaptopPanel {
        closed: true,
        ..Default::default()
    };
    let DesktopOutputResolution::Active(state) =
        panel.select(available, &probes, &profile, None, OutputRecovery::Desired)
    else {
        panic!()
    };
    let requests = resolved_requests(&probes, &state).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].connector, probes[0].connector);
    assert!(!panel.observe(false));
}

#[test]
fn an_inherited_panel_is_restored_and_explicit_exclusions_are_respected() {
    let probes = screens();
    let mut profile = automatic();
    profile.inherit_sophia = true;
    profile.enable_unnamed = false;
    profile.named = probes
        .iter()
        .enumerate()
        .map(|(i, p)| sophia_config::DesktopNamedOutputCandidate {
            connector: p.connector.clone(),
            policy_key: Some(i as u64 + 1),
            mode: None,
            scale: None,
            position: Some((1920 * i as i32, 0)),
            transform: None,
            enabled: None,
            focus_at_startup: None,
            vrr: None,
            mirror_fit: None,
            mirror: Vec::new(),
        })
        .collect();
    let dock = choose(&probes, &profile, None, true, OutputRecovery::Desired);
    assert_eq!(resolved_requests(&probes, &dock).unwrap().len(), 1);
    assert_eq!(dock.policy_keys, [(probes[1].connector.clone(), 2)].into());
    let opened = choose(
        &probes,
        &profile,
        Some(&dock),
        false,
        OutputRecovery::Desired,
    );
    assert_eq!(resolved_requests(&probes, &opened).unwrap().len(), 2);
    assert_eq!(opened.policy_keys.len(), 2);
    profile.named[1].enabled = Some(false);
    let state = choose(&probes, &profile, None, true, OutputRecovery::Desired);
    let requests = resolved_requests(&probes, &state).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].connector, probes[0].connector);
}
