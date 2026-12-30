use super::*;
#[test]
fn no_crossover_between_the_trial_and_normal_profiles() {
    let o = options(Duration::from_secs(2));
    assert_eq!(
        (
            o.minimum_revision,
            o.maximum_revision,
            o.required_capabilities
        ),
        (16, 16, 0x0200_0781)
    );
    let mut reply = ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision: 16,
            connection_epoch: 1,
            capabilities: 0x0200_0783,
            max_label_bytes: 12,
            max_descriptors: 1,
            max_pending_activations: 2,
        },
        limits_published: true,
    };
    accept(&o, &reply).unwrap();
    for i in 0..64 {
        let bit = 1u64 << i;
        let changed = ShellClientOptions {
            required_capabilities: o.required_capabilities ^ bit,
            ..o
        };
        assert!(request(&changed).is_err());
        reply.welcome.capabilities ^= bit;
        assert!(accept(&o, &reply).is_err());
        reply.welcome.capabilities ^= bit;
    }
    for (lo, hi) in [(10, 10), (15, 16), (16, 17), (15, 18)] {
        assert!(
            request(&ShellClientOptions {
                minimum_revision: lo,
                maximum_revision: hi,
                ..o
            })
            .is_err()
        );
    }
    reply.limits_published = false;
    assert!(accept(&o, &reply).is_err());
    reply.limits_published = true;
    let standard = ShellClientOptions {
        minimum_revision: 10,
        maximum_revision: 10,
        required_capabilities: 0x8781,
        ..o
    };
    assert!(accept(&standard, &reply).is_err());
    reply.welcome.selected_revision = 10;
    assert!(accept(&o, &reply).is_err());
    reply.welcome.capabilities = 0x8783;
    assert!(accept(&o, &reply).is_err());
    accept(&standard, &reply).unwrap();
}
