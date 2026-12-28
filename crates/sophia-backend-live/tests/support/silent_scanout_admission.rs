use super::silent_part::may_set_aside;

#[test]
fn one_monitor_of_a_card_goes_aside_and_only_while_another_works() {
    assert!(may_set_aside(&[1], &[], true));
    assert!(may_set_aside(&[1, 2], &[], true), "one on each card");
    assert!(may_set_aside(&[2], &[1], true), "the other card");
    assert!(!may_set_aside(&[1, 1], &[], true), "two on one card");
    assert!(!may_set_aside(&[1], &[1], true), "the card has one already");
    assert!(!may_set_aside(&[1], &[], false), "no monitor is left");
    assert!(!may_set_aside(&[], &[], true), "nobody is silent");
}

#[test]
fn a_silent_monitor_stays_usable_beside_its_own_part() {
    use super::silent_part::LiveSilentRoute;
    let handle = |id| std::num::NonZeroU32::new(id).unwrap();
    let route = |card_device, connector: u32| LiveSilentRoute {
        card_device,
        selection: crate::LibdrmNativePrimaryPlaneSelection::new(
            handle(connector).into(),
            handle(41).into(),
            handle(51).into(),
            sophia_protocol::Size {
                width: 1920,
                height: 1080,
            },
            None,
        ),
    };
    let routes = [route(1, 21), route(2, 31)];
    let others = |card, connector| {
        LiveSilentRoute::others_on(&routes, card, connector)
            .iter()
            .map(|selection| selection.connector_id())
            .collect::<Vec<_>>()
    };
    assert_eq!(others(1, Some(21)), [0; 0], "its own");
    assert_eq!(others(1, Some(22)), [21], "another monitor of the card");
    assert_eq!(others(1, None), [21], "the choice for all");
    assert_eq!(others(3, None), [0; 0], "another card");
}
