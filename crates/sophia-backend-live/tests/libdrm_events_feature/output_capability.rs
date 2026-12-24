fn native_output_capability() -> LibdrmNativeOutputCapability {
    let mode = LibdrmNativeOutputTiming::new(2560, 1440, 120_000);
    LibdrmNativeOutputCapability::new(
        OutputId::from_raw(1),
        10,
        "DP-1",
        [mode],
        Some(mode),
        mode,
        LibdrmNativeVrrPropertyDiscoveryStatus::Discovered,
    )
    .unwrap()
}

#[test]
fn native_output_capability_requires_consistent_bounded_identity_and_modes() {
    let capability = native_output_capability();
    assert_eq!(capability.output(), OutputId::from_raw(1));
    assert_eq!(capability.connector_id(), 10);
    assert_eq!(capability.connector_name(), "DP-1");
    assert_eq!(capability.modes(), [capability.selected_mode()]);
    assert_eq!(
        capability.preferred_mode(),
        Some(capability.selected_mode())
    );

    let mode = capability.selected_mode();
    assert!(
        LibdrmNativeOutputCapability::new(
            OutputId::from_raw(1),
            10,
            "../card0",
            [mode],
            Some(mode),
            mode,
            LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
        )
        .is_err()
    );
    assert!(
        LibdrmNativeOutputCapability::new(
            OutputId::from_raw(1),
            10,
            "DP-1",
            [mode],
            Some(mode),
            LibdrmNativeOutputTiming::new(1920, 1080, 60_000),
            LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
        )
        .is_err()
    );
}

#[test]
fn native_output_vrr_requires_complete_properties() {
    assert!(native_output_capability().vrr_configurable());
    let mode = LibdrmNativeOutputTiming::new(2560, 1440, 120_000);
    let capability = LibdrmNativeOutputCapability::new(
        OutputId::from_raw(1),
        10,
        "DP-1",
        [mode],
        Some(mode),
        mode,
        LibdrmNativeVrrPropertyDiscoveryStatus::MissingEnableProperty,
    )
    .unwrap();
    assert!(!capability.vrr_configurable());
    assert_eq!(
        capability.vrr_status(),
        LibdrmNativeVrrPropertyDiscoveryStatus::MissingEnableProperty
    );
}

#[test]
fn the_internal_panel_is_the_one_built_in_connector_or_none() {
    let mode = LibdrmNativeOutputTiming::new(1920, 1200, 60_000);
    let on = |output, connector, name: &str| {
        LibdrmNativeOutputCapability::new(
            OutputId::from_raw(output),
            connector,
            name,
            [mode],
            Some(mode),
            mode,
            LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
        )
        .unwrap()
    };
    let (external, panel) = (on(1, 10, "DP-1"), on(2, 11, "eDP-1"));

    // Not the first output, and not one whose name merely contains the kind.
    assert_eq!(
        internal_panel_output(&[external.clone(), panel.clone()]),
        Some(OutputId::from_raw(2))
    );
    assert_eq!(internal_panel_output(&[external.clone()]), None);
    assert_eq!(internal_panel_output(&[on(3, 12, "HDMI-A-eDP-1")]), None);
    assert_eq!(internal_panel_output(&[]), None);

    // Two built-in connectors: which one carries the touch layer is unknown.
    assert_eq!(internal_panel_output(&[panel, on(3, 12, "LVDS-1")]), None);
}
