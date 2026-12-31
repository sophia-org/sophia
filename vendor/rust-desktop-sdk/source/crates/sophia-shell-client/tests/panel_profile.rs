//! A panel consumer must carry its launch attachment into negotiation.
#![cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]

use sophia_shell_client::{ExclusivePanel, ShellClientError, ShellClientOptions, ShellConnection};
use std::time::Duration;

#[test]
fn paired_panel_requires_the_launch_attachment() {
    let timeout = Duration::from_secs(1);
    let options = ShellClientOptions::panel_pull(timeout);
    assert_eq!(options.minimum_revision, 19);
    assert_eq!(options.maximum_revision, 19);
    assert_eq!(options.required_capabilities, 0x3004_0781);
    assert_eq!(options.handshake_timeout, timeout);
    assert_eq!(ExclusivePanel::CAPACITY, 4 << 20);

    // No endpoint lookup or connection attempt is allowed for this profile.
    assert!(matches!(
        ShellConnection::connect_files("", options),
        Err(ShellClientError::MissingCapability)
    ));
}
