#![cfg(test)]

use super::super::tests::{probe, profile};
use super::*;
use sophia_config::{
    DesktopNamedOutputCandidate, DesktopOutputAvailability, DesktopOutputMode, DesktopOutputScale,
};

const FIRST: &str = "pci-0000:03:00.0/DP-1";
const SECOND: &str = "pci-0000:16:00.0/HDMI-A-1";

fn two_probes() -> Vec<LiveNativeOutputProbe> {
    let mut second = probe(SECOND);
    second.gpu_identity = Some("pci-0000:16:00.0".into());
    second
        .modes
        .push(LibdrmNativeOutputTiming::new(2560, 1440, 120_000));
    vec![probe(FIRST), second]
}

fn named(connector: &str, key: u64, position: i32) -> DesktopNamedOutputCandidate {
    DesktopNamedOutputCandidate {
        connector: connector.into(),
        policy_key: Some(key),
        mode: None,
        scale: Some(DesktopOutputScale::FixedMilli(1_000)),
        position: Some((position, 0)),
        transform: None,
        enabled: Some(true),
        focus_at_startup: Some(connector == FIRST),
        vrr: None,
        mirror_fit: None,
        mirror: Vec::new(),
    }
}

/// Two monitors, the first with the focus, the second away from 60 Hz.
fn two_named(availability: DesktopOutputAvailability) -> DesktopOutputCandidate {
    let mut profile = profile();
    profile.availability = availability;
    profile.fallback_policy_key = None;
    let mut second = named(SECOND, 2, 1920);
    second.mode = Some(DesktopOutputMode::Exact {
        width: 2560,
        height: 1440,
        refresh_millihz: 120_000,
    });
    profile.named = vec![named(FIRST, 1, 0), second];
    profile
}

fn silent(connectors: &[&str]) -> SilentMonitors {
    let late = LiveFirstPictureTimeout {
        heads: Vec::new(),
        limit: std::time::Duration::from_secs(10),
        cleanup: None,
    };
    let mut silent = SilentMonitors::default();
    for connector in connectors {
        silent.note((*connector).to_owned(), &late);
    }
    silent
}

fn choose(
    silent: &SilentMonitors,
    probes: &[LiveNativeOutputProbe],
    profile: &DesktopOutputCandidate,
) -> Option<DesktopOutputReconciliation> {
    let resolution = resolve_probe_policy(probes, profile, None).unwrap();
    match silent.leave_out(resolution, probes, profile, None).unwrap() {
        DesktopOutputResolution::Active(chosen) => Some(chosen),
        DesktopOutputResolution::Waiting { .. } => None,
    }
}

fn lit(chosen: &DesktopOutputReconciliation) -> Vec<&str> {
    chosen
        .outputs
        .iter()
        .filter(|output| output.enabled)
        .map(|output| output.connector.as_str())
        .collect()
}

const BOTH: [DesktopOutputAvailability; 2] = [
    DesktopOutputAvailability::Strict,
    DesktopOutputAvailability::Adaptive,
];

#[test]
fn the_other_monitor_is_chosen_with_its_own_settings_even_if_the_silent_one_has_the_focus() {
    let probes = two_probes();
    for availability in BOTH {
        let profile = two_named(availability);
        let chosen = choose(&silent(&[FIRST]), &probes, &profile).unwrap();
        assert_eq!(lit(&chosen), [SECOND], "{availability:?}");
        let second = chosen
            .outputs
            .iter()
            .find(|output| output.connector == SECOND)
            .unwrap();
        assert_eq!(second.mode, DesktopOutputTiming::new(2560, 1440, 120_000));
        assert_eq!(chosen.policy_keys, [(SECOND.to_owned(), 2)].into());
        let requests = resolved_requests(&probes, &chosen).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].connector, SECOND);

        let chosen = choose(&silent(&[SECOND]), &probes, &profile).unwrap();
        assert_eq!(lit(&chosen), [FIRST], "{availability:?}");
    }
}

#[test]
fn a_cleared_list_brings_the_silent_monitor_back() {
    let probes = two_probes();
    for availability in BOTH {
        let profile = two_named(availability);
        let mut silent = silent(&[FIRST]);
        silent.clear();
        assert_eq!(
            lit(&choose(&silent, &probes, &profile).unwrap()),
            [FIRST, SECOND]
        );
        assert!(silent.ends_login("nothing is silent").is_none());
    }
}

#[test]
fn without_any_other_monitor_none_is_chosen_and_the_first_time_out_names_the_cause() {
    let probes = two_probes();
    for availability in BOTH {
        let silent = silent(&[FIRST, SECOND]);
        assert!(choose(&silent, &probes, &two_named(availability)).is_none());
        let error = silent.ends_login("no other monitor is left").unwrap();
        assert_eq!(
            crate::diagnostics::failure_code(error.as_ref()),
            "first_picture_timeout"
        );
    }
}

#[test]
fn strict_still_demands_connected_monitors_and_lights_none_it_does_not_name() {
    let mut profile = two_named(DesktopOutputAvailability::Strict);
    let mut absent = two_probes();
    absent[1].connected = false;
    assert!(
        resolve_probe_policy(&absent, &profile, None).is_err(),
        "a missing monitor is refused as before"
    );
    profile.named.pop();
    assert!(choose(&silent(&[FIRST]), &two_probes(), &profile).is_none());
    profile.availability = DesktopOutputAvailability::Adaptive;
    let chosen = choose(&silent(&[FIRST]), &two_probes(), &profile).unwrap();
    assert_eq!(lit(&chosen), [SECOND], "adaptive has its fallback");
}

#[test]
fn a_mirror_group_goes_as_a_whole() {
    let mut mirror = probe("pci-0000:03:00.0/DP-3");
    mirror.connector_id = 3;
    let mut probes = two_probes();
    probes.push(mirror);
    // A mirror group needs its primary's preferred mode.
    probes[0].preferred_mode = probes[0].modes.first().copied();
    for availability in BOTH {
        let mut profile = two_named(availability);
        profile.named[0].mirror = vec!["pci-0000:03:00.0/DP-3".into()];
        let chosen = choose(&silent(&["pci-0000:03:00.0/DP-3"]), &probes, &profile).unwrap();
        assert_eq!(lit(&chosen), [SECOND], "{availability:?}");
    }
}

#[test]
fn a_monitor_with_a_part_aside_stays_out_until_the_part_is_gone_and_something_happens() {
    let probes = two_probes();
    for availability in BOTH {
        let profile = two_named(availability);
        let mut silent = SilentMonitors::default();
        silent.hold_aside([FIRST].into_iter());
        silent.clear();
        assert_eq!(lit(&choose(&silent, &probes, &profile).unwrap()), [SECOND]);

        let since = silent.since().clone();
        assert_eq!(since.keys().collect::<Vec<_>>(), [FIRST]);
        silent.hold_aside([FIRST].into_iter());
        assert_eq!(*silent.since(), since, "the time is that of the first note");

        // Its late picture is seen. The list stays, so another monitor that
        // works is not disturbed.
        assert!(!silent.reported());
        silent.hold_aside(std::iter::empty());
        assert!(silent.reported());
        assert_eq!(*silent.since(), since);
        silent.clear();
        assert!(silent.since().is_empty() && !silent.reported());
        assert_eq!(
            lit(&choose(&silent, &probes, &profile).unwrap()),
            [FIRST, SECOND]
        );
    }
}

#[test]
fn an_overdue_page_flip_leaves_its_monitor_out_until_an_event_and_names_a_failed_rebuild() {
    let probes = two_probes();
    let stalled = LivePageFlipHardStall {
        head: sophia_engine::RenderHeadId::from_raw(1),
        retirements: 551,
    };
    let code = |silent: &SilentMonitors| {
        crate::diagnostics::failure_code(silent.ends_rebuild("held".into()).as_ref())
    };
    for availability in BOTH {
        let profile = two_named(availability);
        let mut silent = SilentMonitors::default();
        assert_ne!(code(&silent), "page_flip_hard_stall");
        silent.note_stall(stalled, vec![FIRST.to_owned()]);
        assert_eq!(lit(&choose(&silent, &probes, &profile).unwrap()), [SECOND]);
        assert_eq!(silent.since().keys().collect::<Vec<_>>(), [FIRST]);
        assert_eq!(code(&silent), "page_flip_hard_stall");

        // Reported while the old owner drained: still out, but no longer silent.
        silent.hold_aside(std::iter::empty());
        assert!(!silent.reported(), "the old owner has not left yet");
        silent.owner_left(std::iter::empty());
        assert!(silent.reported());
        assert_eq!(lit(&choose(&silent, &probes, &profile).unwrap()), [SECOND]);

        silent.clear();
        assert_eq!(
            lit(&choose(&silent, &probes, &profile).unwrap()),
            [FIRST, SECOND]
        );
        assert_ne!(code(&silent), "page_flip_hard_stall");
    }
}

#[test]
fn every_monitor_may_be_silent_and_the_first_late_picture_counts() {
    let probes = two_probes();
    let stalled = LivePageFlipHardStall {
        head: sophia_engine::RenderHeadId::from_raw(1),
        retirements: 551,
    };
    for availability in BOTH {
        let profile = two_named(availability);
        let mut silent = SilentMonitors::default();
        silent.note_stall(stalled, vec![FIRST.to_owned()]);
        silent.note_stall(stalled, vec![SECOND.to_owned()]);
        silent.owner_left([FIRST, SECOND].into_iter());
        assert!(!silent.reported(), "both pictures are still out");
        assert!(choose(&silent, &probes, &profile).is_none());

        silent.hold_aside([SECOND].into_iter());
        assert!(silent.reported());
        silent.clear();
        assert!(!silent.reported(), "one attempt for each report");
        assert_eq!(lit(&choose(&silent, &probes, &profile).unwrap()), [FIRST]);
    }
}

#[test]
fn a_login_that_ends_with_a_silent_monitor_says_so_once_and_stores_no_connector() {
    assert_eq!(unreported_at_end(std::iter::empty()), None);
    let line = unreported_at_end([FIRST, SECOND].into_iter()).unwrap();
    assert!(line.contains(FIRST) && line.contains(SECOND));
    assert_eq!(
        crate::diagnostics::reduced_record(&line).as_deref(),
        Some("sophia_live_output_topology schema=1 status=ended_unreported monitors=2")
    );
}

#[test]
fn a_screen_that_refused_its_first_flip_is_left_out_until_an_event() {
    let refused = LiveBorrowedFlipRefusal {
        head: sophia_engine::RenderHeadId::from_raw(2),
    };
    let probes = two_probes();
    for availability in BOTH {
        let profile = two_named(availability);
        let mut silent = SilentMonitors::default();
        assert!(silent.note_refused_flip(refused, vec![SECOND.to_owned()]));
        for _ in 0..2 {
            let chosen = choose(&silent, &probes, &profile).unwrap();
            assert_eq!(lit(&chosen), [FIRST], "no rebuild brings it back");
        }
        assert!(!silent.reported(), "nothing of it is still out");
        silent.clear();
        let chosen = choose(&silent, &probes, &profile).unwrap();
        assert_eq!(lit(&chosen), [FIRST, SECOND]);
    }
    let mut silent = SilentMonitors::default();
    assert!(!silent.note_refused_flip(refused, Vec::new()), "unknown");
}

fn refused_picture() -> sophia_backend_live::LiveBorrowedPictureRefusal {
    sophia_backend_live::LiveBorrowedPictureRefusal::new(
        sophia_engine::RenderHeadId::from_raw(2),
        "no drawing target",
    )
}

/// A panel away from 60 Hz that also advertises a larger 60 Hz mode, and a dock.
fn panel_and_dock() -> ([LiveNativeOutputProbe; 2], DesktopOutputCandidate) {
    let mut panel = probe(FIRST);
    panel.modes = vec![
        LibdrmNativeOutputTiming::new(1280, 800, 75_000),
        LibdrmNativeOutputTiming::new(3840, 2160, 60_000),
    ];
    panel.preferred_mode = Some(panel.modes[0]);
    let mut profile = profile();
    profile.enable_unnamed = true;
    profile.fallback_policy_key = None;
    ([panel, probe(SECOND)], profile)
}

#[test]
fn a_refused_borrowed_picture_leaves_the_panel_as_it_was_until_an_event() {
    let (probes, profile) = panel_and_dock();
    let mut silent = SilentMonitors::default();
    let both = choose(&silent, &probes, &profile).unwrap();
    assert_eq!(lit(&both), [FIRST, SECOND]);
    assert!(
        silent.note_refused_picture(&refused_picture(), &profile, |head| {
            assert_eq!(head.raw(), 2);
            Some(vec![SECOND.to_owned()])
        })
    );
    // At a login nothing is committed yet; in a running session both were.
    for previous in [None, Some(&both)] {
        let resolution = resolve_probe_policy(&probes, &profile, previous).unwrap();
        let DesktopOutputResolution::Active(chosen) = silent
            .leave_out(resolution, &probes, &profile, previous)
            .unwrap()
        else {
            panic!("the panel is there")
        };
        assert_eq!(lit(&chosen), [FIRST]);
        let panel = |chosen: &DesktopOutputReconciliation| {
            let mut outputs = chosen.outputs.iter();
            outputs.find(|output| output.connector == FIRST).cloned()
        };
        assert_eq!(panel(&chosen), panel(&both));
        assert!(chosen.adjustments.is_empty());
    }
    silent.clear();
    assert_eq!(
        lit(&choose(&silent, &probes, &profile).unwrap()),
        [FIRST, SECOND]
    );
}

#[test]
fn only_a_named_adaptive_refusal_beside_another_screen_is_answered_and_only_once() {
    let (_, mut profile) = panel_and_dock();
    let dock = |_| Some(vec![SECOND.to_owned()]);
    let mut silent = SilentMonitors::default();
    let unnamed: Box<dyn Error> = "topology renderer preparation failed".into();
    assert!(!silent.note_refused_picture(unnamed.as_ref(), &profile, dock));
    assert!(!silent.note_refused_picture(&refused_picture(), &profile, |_| None));
    assert!(!silent.note_refused_picture(&refused_picture(), &profile, |_| Some(Vec::new())));
    profile.availability = DesktopOutputAvailability::Strict;
    assert!(!silent.note_refused_picture(&refused_picture(), &profile, dock));
    assert!(silent.since().is_empty());

    profile.availability = DesktopOutputAvailability::Adaptive;
    assert!(silent.note_refused_picture(&refused_picture(), &profile, dock));
    assert!(!silent.reported(), "nothing of it is still out");
    assert!(
        !silent.note_refused_picture(&refused_picture(), &profile, dock),
        "a second refusal spends the ordinary allowance"
    );
}

/// Startup answers it, and so does a rebuild long after startup.
#[test]
fn both_owner_loop_paths_ask_about_a_refused_picture() {
    let startup = include_str!("../../src/live_session/owner_loop/physical_input_loop.rs");
    assert!(startup.contains("|| silent_monitors.observe_refused_picture("));
    let rebuild = include_str!("../../src/live_session/owner_loop/topology_phase.rs");
    let (_, silent) = rebuild
        .split_once("let silent = startup_topology_recovery_pending")
        .unwrap();
    let (silent, _) = silent.split_once(';').unwrap();
    assert!(silent.contains("|| silent_monitors.observe_refused_picture("));
}
