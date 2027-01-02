#![cfg(test)]

use super::*;

fn probe(name: &str) -> LiveNativeOutputProbe {
    LiveNativeOutputProbe {
        connector: name.into(),
        gpu_identity: None,
        connector_id: 1,
        built_in: false,
        connected: true,
        modes: vec![LibdrmNativeOutputTiming::new(1920, 1080, 60_000)],
        preferred_mode: Some(LibdrmNativeOutputTiming::new(1920, 1080, 60_000)),
        usable: true,
        vrr_capable: true,
    }
}

fn request(name: &str) -> LiveNativeOutputRequest {
    LiveNativeOutputRequest {
        connector: name.into(),
        mode: LibdrmNativeOutputTiming::new(1920, 1080, 60_000),
        scale: 1,
        vrr: sophia_protocol::OutputVrrPolicy::Disabled,
        mirror_of: None,
    }
}

#[cfg(feature = "drm-hotplug")]
#[test]
fn a_card_without_a_render_sibling_leaves_the_panel_usable() {
    let panel = "pci-0000:01:00.0/eDP-1";
    let dock = "usb-1/DP-1";
    let mut probes = [probe(panel), probe(dock)];
    // Both cards report connector id 1. Card enumeration is the reverse
    // of the sorted connector list.
    let cards = BTreeMap::from([(dock.to_owned(), 0), (panel.to_owned(), 1)]);
    let mut unavailable = Vec::new();
    filter_render_cards(
        &mut probes,
        &cards,
        LiveRendererBorrowing::Never,
        |index| Ok([CardRendering::Borrowed, CardRendering::Own][index]),
        |name| {
            unavailable.push(name.to_owned());
        },
    )
    .unwrap();
    assert_eq!(unavailable, [dock]);
    assert!(probes[1].connected && !probes[1].usable);
    assert!(validate_requests(&probes, vec![request(dock)]).is_err());
    assert!(validate_requests(&probes, vec![request(panel)]).is_ok());
}

#[cfg(feature = "drm-hotplug")]
fn kept(borrowing: LiveRendererBorrowing, screens: &[(CardRendering, bool)]) -> Vec<bool> {
    let mut probes = Vec::new();
    let mut cards = BTreeMap::new();
    for (index, (_, connected)) in screens.iter().enumerate() {
        let mut screen = probe(&format!("DP-{index}"));
        screen.connected = *connected;
        cards.insert(screen.connector.clone(), index);
        probes.push(screen);
    }
    let rendering = |index: usize| Ok(screens[index].0);
    filter_render_cards(&mut probes, &cards, borrowing, rendering, |_| {}).unwrap();
    probes.iter().map(|probe| probe.usable).collect()
}

#[cfg(feature = "drm-hotplug")]
#[test]
fn a_borrowing_screen_is_kept_only_when_asked_for_and_last_only_when_alone() {
    use CardRendering::{Borrowed, None, Own};
    use LiveRendererBorrowing::{Allowed, LastResort, Never};
    let dock_and_panel = [(Borrowed, true), (Own, true)];
    assert_eq!(kept(Never, &dock_and_panel), [false, true]);
    assert_eq!(kept(Allowed, &dock_and_panel), [true, true]);
    assert_eq!(kept(LastResort, &dock_and_panel), [false, true]);
    // A panel that is not connected is no other screen.
    assert!(kept(LastResort, &[(Borrowed, true), (Own, false)])[0]);
    for borrowing in [Never, Allowed, LastResort] {
        assert_eq!(kept(borrowing, &[(None, true), (Own, true)]), [false, true]);
    }
}

#[cfg(feature = "drm-hotplug")]
#[test]
fn only_a_missing_or_ambiguous_donor_is_about_the_borrowing_screen() {
    use crate::LiveRenderDeviceInventoryError as E;
    assert!(no_single_donor(&E::DiscoveryUnavailable) && no_single_donor(&E::AmbiguousRenderNode));
    for error in [
        E::InvalidSeat,
        E::CapacityExceeded,
        E::OpenFailed,
        E::IdentityChanged,
        E::InvalidDevice,
    ] {
        assert!(!no_single_donor(&error), "{error:?}");
    }
}

#[cfg(feature = "drm-hotplug")]
#[test]
fn a_failed_inventory_refuses_the_probe_and_changes_no_screen() {
    let mut probes = [probe("DP-1")];
    let cards = BTreeMap::from([("DP-1".to_owned(), 0)]);
    let failed = filter_render_cards(
        &mut probes,
        &cards,
        LiveRendererBorrowing::Allowed,
        |_| Err(io::Error::other("inventory changed")),
        |_| panic!("nothing was decided"),
    );
    assert!(failed.is_err() && probes[0].usable);
}

#[test]
fn resolved_requests_cannot_add_devices_or_exceed_probed_capabilities() {
    let probes = vec![probe("DP-1")];
    assert!(validate_requests(&probes, vec![request("DP-1")]).is_ok());
    for requests in [
        vec![],
        vec![request("DP-2")],
        vec![request("DP-1"), request("DP-1")],
    ] {
        assert!(validate_requests(&probes, requests).is_err());
    }
    for variant in 0..4 {
        let mut probes = probes.clone();
        let mut requested = request("DP-1");
        match variant {
            0 => probes[0].connected = false,
            1 => probes[0].usable = false,
            2 => requested.mode.width = 1234,
            _ => requested.scale = 0,
        }
        assert!(validate_requests(&probes, vec![requested]).is_err());
    }
}

#[test]
fn resolved_mirrors_require_one_enabled_primary_and_consistent_settings() {
    let probes = vec![probe("DP-1"), probe("DP-2")];
    let primary = request("DP-1");
    let mut member = request("DP-2");
    member.mirror_of = Some("DP-1".into());
    assert!(validate_requests(&probes, vec![primary.clone(), member.clone()]).is_ok());
    assert!(validate_requests(&probes, vec![member.clone()]).is_err());
    member.scale = 2;
    assert!(validate_requests(&probes, vec![primary.clone(), member.clone()]).is_err());
    member.scale = 1;
    let mut cycle = primary;
    cycle.mirror_of = Some("DP-2".into());
    assert!(validate_requests(&probes, vec![cycle, member]).is_err());
}

#[test]
fn only_internal_interfaces_are_panels() {
    use ::drm::control::connector::Interface::*;
    for internal in [EmbeddedDisplayPort, LVDS, DSI] {
        assert!(is_panel(internal));
    }
    for other in [DisplayPort, DVII, HDMIA, USB, Unknown] {
        assert!(!is_panel(other));
    }
}
