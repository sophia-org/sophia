// The root is one window id in every namespace. What the registry keeps under
// it stays within the namespace it was made in (t468).
//
// WHAT THESE PROVE. A do-not-propagate mask and a Present selection made on
// the root in one namespace are found in that namespace and in no other. The
// mask has no effect a client could observe: nothing propagates past the
// root. The deliveries that a client can observe are in
// tests/x11_wire/root_namespace_socket.rs.

mod shared_root_registry {
    use super::*;
    use std::num::NonZeroUsize;

    const HERE: NamespaceId = NamespaceId::from_raw(1);
    const THERE: NamespaceId = NamespaceId::from_raw(2);
    const ROOT: XResourceId = XResourceId::new(X_SETUP_DEFAULT_ROOT as u64, 1);

    #[test]
    fn a_do_not_propagate_mask_is_its_namespaces_own() {
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
        let stops = |namespace| broker.registry.core_do_not_propagate(namespace, ROOT, 4).unwrap();
        let set = |namespace, mask| {
            let setter = AuthorityClientId::from_raw(1);
            broker.registry.set_core_do_not_propagate(namespace, setter, ROOT, mask).unwrap();
        };
        set(HERE, 4);
        assert_eq!((stops(HERE), stops(THERE)), (true, false));
        // Clearing one leaves the other.
        set(THERE, 4);
        set(HERE, 0);
        assert_eq!((stops(HERE), stops(THERE)), (false, true));
    }

    #[test]
    fn present_notices_go_to_the_presenting_namespace() {
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(8).unwrap());
        let [presenter, peer, stranger] = [1, 2, 3].map(AuthorityClientId::from_raw);
        let [_presenter_channels, peer_channels, stranger_channels] = [(presenter, HERE), (peer, HERE), (stranger, THERE)]
            .map(|(client, namespace)| {
                let (registration, channels) = broker.registry.register_client(client).unwrap();
                let event = XResourceId::new(0x200000 * client.raw(), 1);
                broker.registry.select_present_input(namespace, client, event, ROOT, 7).unwrap();
                (registration, channels)
            });
        let subscribers = |namespace| {
            let found = broker.registry.present_subscribers(namespace, ROOT, 1).unwrap();
            found.into_iter().map(|(client, _)| client).collect::<Vec<_>>()
        };
        assert_eq!(subscribers(HERE), [presenter, peer]);
        assert_eq!(subscribers(THERE), [stranger]);

        broker.registry.register_surface(presenter, HERE, SurfaceId::new(1, 1), ROOT).unwrap();
        let transaction = TransactionId::from_raw(1);
        let pixmap = XResourceId::new(0x200001, 1);
        broker
            .registry
            .queue_present(transaction, HERE, presenter, ROOT, pixmap, 1, None, false)
            .unwrap();
        // One notice due at once is answered, one ahead of the clock waits
        // for the completion that reaches it.
        let due = broker.registry.prepare_present_msc_notify(HERE, ROOT, 2, 0).unwrap();
        assert_eq!(due.iter().map(|delivery| delivery.recipient).collect::<Vec<_>>(), [presenter, peer]);
        assert!(broker.registry.prepare_present_msc_notify(HERE, ROOT, 3, 5).unwrap().is_empty());
        let copy = AuthorityPresentCompletionMode::Copy;
        assert_eq!(broker.route_present_complete(transaction, 1, 5, copy), Ok(true));
        assert_eq!(broker.route_present_idle(transaction), Ok(true));

        let heard = std::iter::from_fn(|| peer_channels.1.protocol.try_recv().ok()).collect::<Vec<_>>();
        assert!(
            matches!(
                heard[..],
                [
                    XClientEvent::PresentCompleteNotify { serial: 3, kind: 1, .. },
                    XClientEvent::PresentCompleteNotify { serial: 1, kind: 0, .. },
                    XClientEvent::PresentIdleNotify { serial: 1, .. },
                ]
            ),
            "{heard:?}"
        );
        assert!(stranger_channels.1.protocol.try_recv().is_err());
    }
}
