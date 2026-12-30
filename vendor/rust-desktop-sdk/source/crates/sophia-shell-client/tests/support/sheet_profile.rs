use super::*;

#[test]
fn exact_private_sheet_profile_only() {
    let hello = options(Duration::from_secs(2));
    let mut reply = ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision: 17,
            connection_epoch: 1,
            capabilities: 0x0400_0783,
            max_label_bytes: 12,
            max_descriptors: 1,
            max_pending_activations: 2,
        },
        limits_published: true,
    };
    accept(&hello, &reply).unwrap();
    for i in 0..64 {
        let bit = 1u64 << i;
        assert!(
            request(&ShellClientOptions {
                required_capabilities: hello.required_capabilities ^ bit,
                ..hello
            })
            .is_err()
        );
        reply.welcome.capabilities ^= bit;
        assert!(accept(&hello, &reply).is_err());
        reply.welcome.capabilities ^= bit;
    }
    for (minimum_revision, maximum_revision) in
        [(10, 10), (13, 13), (16, 16), (16, 17), (17, 18), (10, 18)]
    {
        assert!(
            request(&ShellClientOptions {
                minimum_revision,
                maximum_revision,
                ..hello
            })
            .is_err()
        );
    }
    assert!(
        request(&ShellClientOptions {
            minimum_revision: 6,
            maximum_revision: 18,
            required_capabilities: 0x81,
            ..hello
        })
        .is_err()
    );
}
