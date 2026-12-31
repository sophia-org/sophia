use super::*;

/// A build that cannot share pixels refuses the offer, however it was made.
#[test]
fn shared_pixels_are_refused_where_they_cannot_be_used() {
    let options = ShellClientOptions {
        minimum_revision: 19,
        maximum_revision: 19,
        required_capabilities: 0x1000_09a0,
        handshake_timeout: std::time::Duration::from_secs(1),
    };
    let negotiated = ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision: 19,
            connection_epoch: 41,
            capabilities: 0x1000_09a0,
            max_descriptors: 1,
            max_label_bytes: 1,
            max_pending_activations: 1,
        },
        limits_published: true,
    };
    assert!(validate_negotiated(true, &options, &negotiated).is_err());
}
