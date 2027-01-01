#![cfg(test)]

use super::*;

fn device(name: &str) -> PathBuf {
    Path::new("/sys/devices").join(name)
}

fn gpu(name: &str, minor: u32) -> CardRenderer {
    CardRenderer {
        physical_device: device(name),
        render: Some(RenderCandidate {
            sysfs_node: format!("/sys/class/drm/renderD{minor}").into(),
            physical_device: device(name),
            device_number: rustix::fs::makedev(226, minor),
        }),
    }
}

fn display_only(name: &str) -> CardRenderer {
    CardRenderer {
        physical_device: device(name),
        render: None,
    }
}

#[test]
fn a_display_only_card_borrows_the_one_gpu_in_any_order() {
    let gpu = gpu("gpu", 128);
    let mut cards = vec![
        display_only("dock-a"),
        gpu.clone(),
        display_only("dock-b"),
        display_only("dock-c"),
    ];
    for _ in 0..cards.len() {
        for dock in ["dock-a", "dock-b", "dock-c"] {
            assert_eq!(
                scanout_renderer(&device(dock), &cards),
                Ok(ScanoutRenderer::Donor(gpu.render.clone().unwrap()))
            );
        }
        cards.rotate_left(1);
    }
}

#[test]
fn a_card_with_a_render_node_never_borrows() {
    let cards = [gpu("first", 128), gpu("second", 129)];
    for card in &cards {
        assert_eq!(
            scanout_renderer(&card.physical_device, &cards),
            Ok(ScanoutRenderer::Own(card.render.clone().unwrap()))
        );
    }
}

#[test]
fn no_gpu_or_several_leave_a_display_only_card_without_a_renderer() {
    let dock = device("dock");
    assert_eq!(
        scanout_renderer(&dock, &[display_only("dock"), display_only("other")]),
        Ok(ScanoutRenderer::NoDonor)
    );
    let mut cards = [display_only("dock"), gpu("first", 128), gpu("second", 129)];
    for _ in 0..cards.len() {
        assert_eq!(
            scanout_renderer(&dock, &cards),
            Ok(ScanoutRenderer::AmbiguousDonor)
        );
        cards.rotate_left(1);
    }
}

#[test]
fn only_a_display_only_card_gets_a_donor_and_a_missing_one_is_an_error() {
    let (own, dock) = (device("gpu"), device("dock"));
    let cards = [display_only("dock"), gpu("gpu", 128)];
    assert_eq!(donor(&own, &cards), Ok(None));
    assert_eq!(donor(&dock, &cards), Ok(cards[1].render.clone()));
    assert_eq!(donor(&dock, &cards[..1]), Err(E::DiscoveryUnavailable));
    let cards = [display_only("dock"), gpu("first", 128), gpu("second", 129)];
    assert_eq!(donor(&dock, &cards), Err(E::AmbiguousRenderNode));
}

#[test]
fn an_inconsistent_or_unbounded_inventory_is_refused() {
    let dock = device("dock");
    // Not in the inventory, or in it twice.
    for cards in [
        vec![gpu("gpu", 128)],
        vec![display_only("dock"), display_only("dock"), gpu("gpu", 128)],
    ] {
        assert_eq!(scanout_renderer(&dock, &cards), Err(E::IdentityChanged));
    }
    // A render node of another device.
    let mut moved = gpu("gpu", 128);
    moved.physical_device = device("elsewhere");
    assert_eq!(
        scanout_renderer(&dock, &[display_only("dock"), moved]),
        Err(E::IdentityChanged)
    );
    // Two devices that claim one node number.
    assert_eq!(
        scanout_renderer(
            &dock,
            &[display_only("dock"), gpu("first", 128), gpu("second", 128)]
        ),
        Err(E::AmbiguousRenderNode)
    );
    let mut cards = vec![display_only("dock"), gpu("gpu", 128)];
    cards.extend((0..14).map(|index| display_only(&format!("other-{index}"))));
    assert!(matches!(
        scanout_renderer(&dock, &cards),
        Ok(ScanoutRenderer::Donor(_))
    ));
    cards.push(display_only("one-too-many"));
    assert_eq!(scanout_renderer(&dock, &cards), Err(E::CapacityExceeded));
}
